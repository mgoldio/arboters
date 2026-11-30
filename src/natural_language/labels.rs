use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error as ValueError, StrDeserializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Help,
    Tell,
    SubscriptionList,
    SubscriptionRemove,
    ResponseList,
    Rating,
    Pairing,
    PairingsLink,
    StandingsLink,
    Rules,
    Faq,
    StarterGuide,
    CaptainGuidelines,
    Captains,
    Mods,
    SummonMods,
    NominationUrl,
    NotificationUrl,
    AvailabilityUrl,
    LinkAccounts,
    Available,
    Unavailable,
    Source,
    Version,
    Uptime,
    #[serde(rename = "none")]
    NoCommand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Ends,
    Scheduled,
    Starts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Argument {
    Player,
    League,
    Round,
    Team,
    #[serde(rename = "subscription id")]
    SubscriptionId,
}

/// An argument tag: a token that begins an argument, or continues one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Begins(Argument),
    Inside(Argument),
}

#[derive(Debug, thiserror::Error)]
pub enum LabelsError {
    #[error("labels.json could not be read")]
    Unreadable(#[from] std::io::Error),
    #[error("labels.json names labels arboters does not read")]
    Undecodable(#[from] serde_json::Error),
}

/// What each of the model's outputs means, in the order it writes them, and how it reads text.
#[derive(Debug, Deserialize)]
pub struct Labels {
    pub intents: Vec<Intent>,
    #[serde(rename = "command_events")]
    pub events: Vec<EventSlot>,
    pub argument_tags: Vec<TagSlot>,
    #[serde(rename = "command_prefix")]
    pub prefix: String,
    pub lookahead: usize,
    pub trailing: String,
    commands: HashMap<Intent, Command>,
}

#[derive(Debug, Deserialize)]
struct Command {
    events: Vec<Event>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "EventName")]
pub struct EventSlot(pub Option<Event>);

#[derive(Deserialize)]
#[serde(untagged)]
enum EventName {
    Event(Event),
    NoEvent(NoEvent),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NoEvent {
    None,
}

impl From<EventName> for EventSlot {
    fn from(name: EventName) -> Self {
        match name {
            EventName::Event(event) => Self(Some(event)),
            EventName::NoEvent(NoEvent::None) => Self(None),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct TagSlot(pub Option<Tag>);

impl TryFrom<String> for TagSlot {
    type Error = ValueError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        if name == "outside" {
            return Ok(Self(None));
        }
        let argument = |rest: &str| {
            let rest: StrDeserializer<'_, ValueError> = rest.into_deserializer();
            Argument::deserialize(rest)
        };
        match name.split_once(' ') {
            Some(("begins", rest)) => Ok(Self(Some(Tag::Begins(argument(rest)?)))),
            Some(("inside", rest)) => Ok(Self(Some(Tag::Inside(argument(rest)?)))),
            _ => Err(serde::de::Error::custom(format!(
                "unknown argument tag {name:?}"
            ))),
        }
    }
}

impl Labels {
    pub fn read(path: &Path) -> Result<Self, LabelsError> {
        Self::parse(&std::fs::read_to_string(path)?)
    }

    pub fn parse(json: &str) -> Result<Self, LabelsError> {
        Ok(serde_json::from_str(json)?)
    }

    pub fn events_of(&self, intent: Intent) -> &[Event] {
        self.commands
            .get(&intent)
            .map_or(&[], |command| &command.events)
    }
}

#[cfg(test)]
mod tests;
