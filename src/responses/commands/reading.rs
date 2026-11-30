use crate::natural_language::{CommandReading, Intent};

use super::Action;

pub fn read(reading: &CommandReading) -> Option<Action> {
    match reading.confident()? {
        Intent::Help => Some(Action::Help),
        Intent::ResponseList => Some(Action::List(None)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
