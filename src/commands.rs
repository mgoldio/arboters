use std::convert::Infallible;
use std::fmt;

use futures::future::{BoxFuture, join_all};
use kameo::actor::{ActorRef, ReplyRecipient};
use kameo::message::{Context, Message};
use kameo::{Actor, Reply};

use crate::chat::{CommandReply, Confirmation, IncomingMessage, OutgoingMessage};

pub(crate) const UNRECOGNIZED: &str =
    "I don't know that command. Send `help` to see the commands I know.";

trait Hear: Send + Sync {
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling>>;
}

struct Domain<T: Send + 'static, P> {
    parse: P,
    answerer: ReplyRecipient<T, Handling>,
}

impl<T, P> Hear for Domain<T, P>
where
    T: fmt::Debug + Send + 'static,
    P: Fn(&IncomingMessage) -> Option<T> + Send + Sync,
{
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling>> {
        let found = (self.parse)(message)?;
        let answerer = self.answerer.clone();
        Some(Box::pin(async move {
            answerer.ask(found).await.unwrap_or_else(|error| {
                tracing::warn!(error = ?error, "listener failed to take a command");
                Handling::Declined
            })
        }))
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
    #[must_use]
    pub fn new<T, P>(parse: P, answerer: ReplyRecipient<T, Handling>) -> Self
    where
        T: fmt::Debug + Send + 'static,
        P: Fn(&IncomingMessage) -> Option<T> + Send + Sync + 'static,
    {
        Self(Box::new(Domain { parse, answerer }))
    }
}

impl fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Listener").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct Commands {
    listeners: Vec<Listener>,
}

impl Commands {
    #[must_use]
    pub const fn new(listeners: Vec<Listener>) -> Self {
        Self { listeners }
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
        let matched = self
            .listeners
            .iter()
            .filter_map(|Listener(listener)| listener.hear(&message));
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
