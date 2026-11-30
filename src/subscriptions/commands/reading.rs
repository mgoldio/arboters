use url::Url;

use crate::game_monitor::GameEventKind;
use crate::natural_language::{Argument, CommandReading, Event, Intent};
use crate::subscriptions::SubscriptionId;

use super::parsing::{Audience, Draft, Mistake, Problem, Tell, WrittenLeague, player};
use super::{Action, Proposal};

pub fn read(reading: &CommandReading, lichess: &Url) -> Option<Action> {
    match reading.confident()? {
        Intent::Help => Some(Action::Help),
        Intent::Tell => Some(tell(reading, lichess).map_or_else(Action::Mistake, |tell| {
            Action::Propose(Proposal::Tell(tell))
        })),
        Intent::SubscriptionList => Some(Action::List),
        Intent::SubscriptionRemove => Some(remove(reading).unwrap_or_else(Action::Mistake)),
        _ => None,
    }
}

fn single(reading: &CommandReading, argument: Argument) -> Result<Option<&str>, Mistake> {
    let mut values = reading.arguments_of(argument);
    let first = values.next();
    if values.any(|value| Some(value) != first) {
        return Err(Mistake::Ambiguous);
    }
    Ok(first)
}

fn remove(reading: &CommandReading) -> Result<Action, Mistake> {
    if reading
        .arguments
        .iter()
        .any(|found| found.argument != Argument::SubscriptionId)
    {
        return Err(Mistake::Ambiguous);
    }
    let id = single(reading, Argument::SubscriptionId)?
        .and_then(|id| id.trim_start_matches('#').parse().ok())
        .ok_or(Mistake::Id)?;
    Ok(Action::Propose(Proposal::Remove(SubscriptionId(id))))
}

fn tell(reading: &CommandReading, lichess: &Url) -> Result<Tell, Mistake> {
    for found in &reading.arguments {
        match found.argument {
            Argument::Team => return Err(Mistake::Team),
            Argument::Round => return Err(Mistake::Round),
            Argument::SubscriptionId => return Err(Mistake::Ambiguous),
            Argument::League | Argument::Player => (),
        }
    }
    let event = reading.event.and_then(|event| match event {
        Event::Starts => Some(GameEventKind::GameStarted),
        Event::Ends => Some(GameEventKind::GameFinished),
        Event::Scheduled => None,
    });
    let league =
        single(reading, Argument::League)?.and_then(|league| WrittenLeague::try_new(league).ok());
    let written_player = single(reading, Argument::Player)?;
    let player = written_player.and_then(|written| player(written, lichess));
    let draft = Draft {
        audience: Some(Audience::Me),
        event,
        league,
        player,
    };
    match draft {
        Draft { event: None, .. } => Err(Mistake::Tell(Problem::Event, draft)),
        Draft { league: None, .. } => Err(Mistake::Tell(Problem::League, draft)),
        Draft { player: None, .. } if written_player.is_some() => {
            Err(Mistake::Tell(Problem::Player, draft))
        }
        Draft {
            event: Some(event),
            league: Some(league),
            player,
            ..
        } => Ok(Tell {
            audience: Audience::Me,
            event,
            league,
            player,
        }),
    }
}

#[cfg(test)]
mod tests;
