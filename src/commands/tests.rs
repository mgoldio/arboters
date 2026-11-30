use kameo::actor::Spawn;
use tokio::sync::mpsc;

use super::*;
use crate::chat::{ChatUserId, CommandText, Conversation, MessageId, Revision, Role};
use crate::natural_language::Intent;
use crate::testing::reading;

#[derive(Debug)]
struct Word(&'static str);

#[derive(Debug)]
struct Answerer {
    answer: Option<OutgoingMessage>,
    heard: mpsc::UnboundedSender<&'static str>,
}

impl Actor for Answerer {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        answerer: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(answerer))
    }
}

impl Message<Word> for Answerer {
    type Reply = Handling;

    fn handle(
        &mut self,
        Word(word): Word,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = Handling> + Send {
        self.heard.send(word).unwrap();
        std::future::ready(
            self.answer
                .clone()
                .map_or(Handling::Declined, Handling::Answered),
        )
    }
}

fn message(text: &str) -> IncomingMessage {
    IncomingMessage {
        id: MessageId(1),
        revision: Revision::Original,
        sender: ChatUserId(10),
        role: Role::Member,
        reply_to: Conversation::Direct {
            user_id: ChatUserId(10),
        },
        text: CommandText::new(text),
    }
}

fn listening(
    word: &'static str,
    answer: Option<&str>,
) -> (Listener, mpsc::UnboundedReceiver<&'static str>) {
    let (heard, received) = mpsc::unbounded_channel();
    let answer = answer.map(|text| OutgoingMessage::new(text.to_owned()));
    let answerer = Answerer::spawn(Answerer { answer, heard });
    let listener = Listener::reading(
        move |message: &IncomingMessage| {
            message
                .text
                .split_whitespace()
                .any(|each| each == word)
                .then_some(word)
        },
        move |reading: &CommandReading| (reading.confident() == Some(Intent::Help)).then_some(word),
        |_: &IncomingMessage, word: Option<&'static str>| word.map(Word),
        answerer.reply_recipient::<Word>(),
    );
    (listener, received)
}

#[derive(Debug)]
struct Model {
    reading: CommandReading,
    read: mpsc::UnboundedSender<CommandText>,
}

impl Actor for Model {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        model: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(model))
    }
}

impl Message<ReadCommand> for Model {
    type Reply = Result<CommandReading, ReadingFailed>;

    fn handle(
        &mut self,
        ReadCommand(text): ReadCommand,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = Self::Reply> + Send {
        self.read.send(text).unwrap();
        std::future::ready(Ok(self.reading.clone()))
    }
}

fn model_reading_help() -> (Reader, mpsc::UnboundedReceiver<CommandText>) {
    let (read, received) = mpsc::unbounded_channel();
    let model = Model::spawn(Model {
        reading: reading(Intent::Help, 0.9, None, &[]),
        read,
    });
    (model.reply_recipient::<ReadCommand>(), received)
}

#[tokio::test]
async fn only_listeners_whose_parser_matches_are_asked() {
    let (help, mut help_heard) = listening("help", Some("help"));
    let (tell, mut tell_heard) = listening("tell", Some("tell"));
    let commands = Commands::spawn(Commands::new(vec![help, tell], None));

    let reply = commands.ask(message("tell me")).await.unwrap();

    assert_eq!(reply.markdown(), "tell");
    assert_eq!(tell_heard.recv().await, Some("tell"));
    assert!(help_heard.try_recv().is_err());
}

#[tokio::test]
async fn answers_are_joined_in_the_order_of_the_listeners() {
    let (subscriptions, _subscriptions_heard) = listening("help", Some("subscriptions"));
    let (responses, _responses_heard) = listening("help", Some("responses"));
    let commands = Commands::spawn(Commands::new(vec![subscriptions, responses], None));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(reply.markdown(), "subscriptions\n\nresponses");
}

#[tokio::test]
async fn a_message_no_parser_matches_is_unrecognized() {
    let (help, _help_heard) = listening("help", Some("help"));
    let commands = Commands::spawn(Commands::new(vec![help], None));

    let reply = commands.ask(message("hello")).await.unwrap();

    assert_eq!(reply.markdown(), UNRECOGNIZED);
}

#[tokio::test]
async fn a_message_every_match_declines_is_unrecognized() {
    let (help, mut help_heard) = listening("help", None);
    let commands = Commands::spawn(Commands::new(vec![help], None));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(reply.markdown(), UNRECOGNIZED);
    assert_eq!(help_heard.recv().await, Some("help"));
}

#[tokio::test]
async fn a_message_no_rules_parse_is_given_to_listeners_as_the_model_read_it() {
    let (help, mut help_heard) = listening("help", Some("help"));
    let (reader, mut read) = model_reading_help();
    let commands = Commands::spawn(Commands::new(vec![help], Some(reader)));

    let reply = commands.ask(message("what can you do?")).await.unwrap();

    assert_eq!(reply.markdown(), "help");
    assert_eq!(
        read.recv().await,
        Some(CommandText::new("what can you do?"))
    );
    assert_eq!(help_heard.recv().await, Some("help"));
}

#[tokio::test]
async fn the_model_is_not_asked_about_a_message_the_rules_parse() {
    let (help, _help_heard) = listening("help", Some("help"));
    let (tell, _tell_heard) = listening("tell", Some("tell"));
    let (reader, mut read) = model_reading_help();
    let commands = Commands::spawn(Commands::new(vec![help, tell], Some(reader)));

    let reply = commands.ask(message("tell me")).await.unwrap();

    assert_eq!(reply.markdown(), "tell");
    assert!(read.try_recv().is_err());
}
