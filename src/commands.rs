use std::convert::Infallible;
use std::fmt;

use futures::future::{BoxFuture, join_all};
use kameo::actor::{ActorRef, ReplyRecipient};
use kameo::message::{Context, Message};
use kameo::{Actor, Reply};

use crate::chat::{CommandReply, Confirmation, IncomingMessage, OutgoingMessage};
use crate::natural_language::{CommandReading, ReadCommand, ReadingFailed};

pub(crate) const UNRECOGNIZED: &str =
    "I don't know that command. Send `help` to see the commands I know.";

type Answer = BoxFuture<'static, Handling>;

type ReadThen<'a> = Box<dyn FnOnce(Option<&CommandReading>) -> Option<Answer> + Send + 'a>;

enum Heard<'a> {
    Parsed(Option<Answer>),
    Unparsed(ReadThen<'a>),
}

trait Hear: Send + Sync {
    fn reads(&self) -> bool;
    fn hear<'a>(&'a self, message: &'a IncomingMessage) -> Heard<'a>;
}

type Read<A> = Box<dyn Fn(&CommandReading) -> Option<A> + Send + Sync>;

struct Domain<T: Send + 'static, A, P, B> {
    parse: P,
    read: Option<Read<A>>,
    build: B,
    answerer: ReplyRecipient<T, Handling>,
}

impl<T: fmt::Debug + Send + 'static, A, P, B> Domain<T, A, P, B> {
    fn ask(&self, command: Option<T>) -> Option<Answer> {
        let command = command?;
        let answerer = self.answerer.clone();
        Some(Box::pin(async move {
            answerer.ask(command).await.unwrap_or_else(|error| {
                tracing::warn!(error = ?error, "listener failed to take a command");
                Handling::Declined
            })
        }))
    }
}

impl<T, A, P, B> Hear for Domain<T, A, P, B>
where
    T: fmt::Debug + Send + 'static,
    A: Send + Sync,
    P: Fn(&IncomingMessage) -> Option<A> + Send + Sync,
    B: Fn(&IncomingMessage, Option<A>) -> Option<T> + Send + Sync,
{
    fn reads(&self) -> bool {
        self.read.is_some()
    }

    fn hear<'a>(&'a self, message: &'a IncomingMessage) -> Heard<'a> {
        match (self.parse)(message) {
            Some(action) => Heard::Parsed(self.ask((self.build)(message, Some(action)))),
            None => Heard::Unparsed(Box::new(move |reading| {
                let action = reading
                    .zip(self.read.as_ref())
                    .and_then(|(reading, read)| read(reading));
                self.ask((self.build)(message, action))
            })),
        }
    }
}

#[derive(Debug, Reply)]
pub enum Handling {
    Answered(OutgoingMessage),
    Confirm(OutgoingMessage, Confirmation),
    Declined,
}

pub struct Listener(Box<dyn Hear>);

impl Listener {
    /// Listens for a domain: `parse` reads a command by the domain's rules, `build` turns what was
    /// read, or nothing, into the command its actor takes, and the actor answers it.
    #[must_use]
    pub fn new<T, A, P, B>(parse: P, build: B, answerer: ReplyRecipient<T, Handling>) -> Self
    where
        T: fmt::Debug + Send + 'static,
        A: Send + Sync + 'static,
        P: Fn(&IncomingMessage) -> Option<A> + Send + Sync + 'static,
        B: Fn(&IncomingMessage, Option<A>) -> Option<T> + Send + Sync + 'static,
    {
        Self(Box::new(Domain {
            parse,
            read: None,
            build,
            answerer,
        }))
    }

    /// Listens as `new` does, and also reads what the natural language model read in a command no
    /// domain's rules parse.
    #[must_use]
    pub fn reading<T, A, P, R, B>(
        parse: P,
        read: R,
        build: B,
        answerer: ReplyRecipient<T, Handling>,
    ) -> Self
    where
        T: fmt::Debug + Send + 'static,
        A: Send + Sync + 'static,
        P: Fn(&IncomingMessage) -> Option<A> + Send + Sync + 'static,
        R: Fn(&CommandReading) -> Option<A> + Send + Sync + 'static,
        B: Fn(&IncomingMessage, Option<A>) -> Option<T> + Send + Sync + 'static,
    {
        Self(Box::new(Domain {
            parse,
            read: Some(Box::new(read)),
            build,
            answerer,
        }))
    }
}

impl fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Listener").finish_non_exhaustive()
    }
}

pub type Reader = ReplyRecipient<ReadCommand, CommandReading, ReadingFailed>;

#[derive(Debug)]
pub struct Commands {
    listeners: Vec<Listener>,
    reader: Option<Reader>,
}

impl Commands {
    #[must_use]
    pub const fn new(listeners: Vec<Listener>, reader: Option<Reader>) -> Self {
        Self { listeners, reader }
    }

    async fn read(&self, message: &IncomingMessage) -> Option<CommandReading> {
        let reader = self.reader.as_ref()?;
        if !self
            .listeners
            .iter()
            .any(|Listener(listener)| listener.reads())
        {
            return None;
        }
        reader
            .ask(ReadCommand(message.text.clone()))
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, "the command could not be read"))
            .ok()
    }
}

impl Actor for Commands {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        commands: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(commands))
    }
}

impl Message<IncomingMessage> for Commands {
    type Reply = CommandReply;

    async fn handle(
        &mut self,
        message: IncomingMessage,
        _: &mut Context<Self, Self::Reply>,
    ) -> CommandReply {
        let heard: Vec<Heard<'_>> = self
            .listeners
            .iter()
            .map(|Listener(listener)| listener.hear(&message))
            .collect();
        let parsed = heard.iter().any(|heard| matches!(heard, Heard::Parsed(_)));
        let reading = if parsed {
            None
        } else {
            self.read(&message).await
        };
        let matched = heard.into_iter().filter_map(|heard| match heard {
            Heard::Parsed(answer) => answer,
            Heard::Unparsed(read) => read(reading.as_ref()),
        });
        let mut answers = Vec::new();
        let mut confirmations = Vec::new();
        for handling in join_all(matched).await {
            let answer = match handling {
                Handling::Answered(answer) => answer,
                Handling::Confirm(prompt, confirmation) => {
                    confirmations.push(confirmation);
                    prompt
                }
                Handling::Declined => continue,
            };
            answers.push(answer.markdown().to_owned());
        }
        if answers.is_empty() {
            answers.push(UNRECOGNIZED.to_owned());
        }
        CommandReply {
            message: OutgoingMessage::new(answers.join("\n\n")),
            confirmations,
        }
    }
}

#[cfg(test)]
mod tests;
