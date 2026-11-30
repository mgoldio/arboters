use url::Url;

use crate::game_monitor::GameEventKind;
use crate::natural_language::{Argument, CommandReading, Event, Intent};
use crate::subscriptions::SubscriptionId;

use super::Action;
use super::parsing::{Audience, Draft, Mistake, Problem, Tell, WrittenLeague, player};

pub fn read(reading: &CommandReading, lichess: &Url) -> Option<Action> {
    match reading.confident()? {
        Intent::Help => Some(Action::Help),
        Intent::Tell => Some(tell(reading, lichess).map_or_else(Action::Mistake, Action::Tell)),
        Intent::SubscriptionList => Some(Action::List),
        Intent::SubscriptionRemove => Some(
            reading
                .argument(Argument::SubscriptionId)
                .and_then(|id| id.trim_start_matches('#').parse().ok())
                .map_or(Action::Mistake(Mistake::Id), |id| {
                    Action::Remove(SubscriptionId(id))
                }),
        ),
        _ => None,
    }
}

fn tell(reading: &CommandReading, lichess: &Url) -> Result<Tell, Mistake> {
    let event = reading.event.and_then(|event| match event {
        Event::Starts => Some(GameEventKind::GameStarted),
        Event::Ends => Some(GameEventKind::GameFinished),
        Event::Scheduled => None,
    });
    let league = reading
        .argument(Argument::League)
        .and_then(|league| WrittenLeague::try_new(league).ok());
    let written_player = reading.argument(Argument::Player);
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
