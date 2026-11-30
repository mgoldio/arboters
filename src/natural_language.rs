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

pub use config::Config;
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

/// What the model reads in a command: every intent, most likely first, the event when the most
/// likely intent has events, and the arguments it found.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandReading {
    pub commands: Vec<Chance>,
    pub event: Option<Event>,
    pub arguments: Vec<ArgumentText>,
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
}

impl NaturalLanguage {
    pub fn load(config: &Config) -> Result<Self, LoadError> {
        Ok(Self {
            model: Arc::new(Mutex::new(Model::load(config)?)),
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
        _: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let model = Arc::clone(&self.model);
        tokio::task::spawn_blocking(move || {
            let mut model = model.lock().map_err(|_| ReadingFailed::Poisoned)?;
            Ok(model.read_command(&text)?)
        })
        .await?
    }
}

#[cfg(test)]
mod tests;
