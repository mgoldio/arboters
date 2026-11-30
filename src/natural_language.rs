use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message};

use crate::chat::CommandText;

mod config;
mod labels;
mod model;
mod text;

pub use config::{Config, Probability};
pub use labels::{Argument, Event, Intent, LabelsError};
pub use model::{LoadError, ReadError};

use model::Model;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chance {
    pub intent: Intent,
    pub probability: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgumentText {
    pub argument: Argument,
    pub text: String,
}

/// What the model reads in a command.
///
/// Every intent, most likely first, the event when the most likely intent has events, the
/// arguments it found, and how likely the most likely intent must be to be trusted, unless a
/// reader asks for another `confidence`.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandReading {
    pub commands: Vec<Chance>,
    pub event: Option<Event>,
    pub arguments: Vec<ArgumentText>,
    pub confidence: Probability,
}

impl CommandReading {
    #[must_use]
    pub fn confident(&self) -> Option<Intent> {
        self.intent(self.confidence)
    }

    #[must_use]
    pub fn intent(&self, confidence: Probability) -> Option<Intent> {
        self.commands
            .first()
            .filter(|chance| chance.probability >= confidence.into_inner())
            .map(|chance| chance.intent)
    }

    pub fn arguments_of(&self, argument: Argument) -> impl Iterator<Item = &str> {
        self.arguments
            .iter()
            .filter(move |found| found.argument == argument)
            .map(|found| found.text.as_str())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ReadingFailed {
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error("an earlier reading panicked")]
    Poisoned,
    #[error("the reading stopped before it finished")]
    Stopped(#[from] tokio::task::JoinError),
}

#[derive(Debug)]
pub struct ReadCommand(pub CommandText);

#[derive(Debug)]
pub struct NaturalLanguage {
    model: Arc<Mutex<Model>>,
    confidence: Probability,
}

impl NaturalLanguage {
    pub fn load(config: &Config) -> Result<Self, LoadError> {
        Ok(Self {
            model: Arc::new(Mutex::new(Model::load(config)?)),
            confidence: config.confidence,
        })
    }
}

impl Actor for NaturalLanguage {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        natural_language: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(natural_language))
    }
}

impl Message<ReadCommand> for NaturalLanguage {
    type Reply = Result<CommandReading, ReadingFailed>;

    async fn handle(
        &mut self,
        ReadCommand(text): ReadCommand,
        context: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let model = Arc::clone(&self.model);
        let confidence = self.confidence;
        let reading = tokio::task::spawn_blocking(move || {
            let mut model = model.lock().map_err(|_| ReadingFailed::Poisoned)?;
            Ok(model.read_command(&text, confidence)?)
        })
        .await
        .unwrap_or_else(|stopped| Err(ReadingFailed::Stopped(stopped)));
        if let Err(error @ (ReadingFailed::Poisoned | ReadingFailed::Stopped(_))) = &reading {
            tracing::error!(error = %error, "the model can no longer read");
            context.stop();
        }
        reading
    }
}

#[cfg(test)]
mod tests;
