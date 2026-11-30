use super::*;
use crate::lichess;
use crate::testing::{reading, user_id};

fn read_from(reading: &CommandReading) -> Option<Action> {
    read(reading, &lichess::Config::default().base_url)
}

#[test]
fn a_tell_with_its_event_and_league_subscribes_the_asker() {
    let tell = reading(
        Intent::Tell,
        0.9,
        Some(Event::Starts),
        &[
            (Argument::Player, "PawnKnight"),
            (Argument::League, "Rapid"),
        ],
    );
    assert_eq!(
        read_from(&tell),
        Some(Action::Propose(Proposal::Tell(Tell {
            audience: Audience::Me,
            event: GameEventKind::GameStarted,
            league: WrittenLeague::try_new("rapid").unwrap(),
            player: Some(user_id("pawnknight")),
        })))
    );
}

#[test]
fn a_tell_missing_what_arboters_needs_is_a_mistake_with_what_was_read() {
    let scheduled = reading(
        Intent::Tell,
        0.9,
        Some(Event::Scheduled),
        &[(Argument::League, "rapid")],
    );
    let Some(Action::Mistake(Mistake::Tell(problem, draft))) = read_from(&scheduled) else {
        panic!("a scheduled game is not an event arboters tells");
    };
    assert_eq!(problem, Problem::Event);
    assert_eq!(draft.league, WrittenLeague::try_new("rapid").ok());

    let no_league = reading(Intent::Tell, 0.9, Some(Event::Ends), &[]);
    assert!(matches!(
        read_from(&no_league),
        Some(Action::Mistake(Mistake::Tell(Problem::League, _)))
    ));
}

#[test]
fn a_removal_names_its_subscription_by_id() {
    let remove = reading(
        Intent::SubscriptionRemove,
        0.9,
        None,
        &[(Argument::SubscriptionId, "#9")],
    );
    assert_eq!(
        read_from(&remove),
        Some(Action::Propose(Proposal::Remove(SubscriptionId(9))))
    );
    let no_id = reading(Intent::SubscriptionRemove, 0.9, None, &[]);
    assert_eq!(read_from(&no_id), Some(Action::Mistake(Mistake::Id)));
}

#[test]
fn an_unsure_reading_or_another_domain_s_command_is_not_read() {
    assert_eq!(
        read_from(&reading(Intent::SubscriptionList, 0.3, None, &[])),
        None
    );
    assert_eq!(read_from(&reading(Intent::Rating, 0.9, None, &[])), None);
}

#[test]
fn unsupported_or_conflicting_filters_are_reported() {
    for (extra, mistake) in [
        ((Argument::Team, "Knights"), Mistake::Team),
        ((Argument::Round, "3"), Mistake::Round),
        ((Argument::League, "blitz"), Mistake::Ambiguous),
        ((Argument::Player, "bob"), Mistake::Ambiguous),
    ] {
        let request = reading(
            Intent::Tell,
            0.99,
            Some(Event::Starts),
            &[
                (Argument::League, "rapid"),
                (Argument::Player, "alice"),
                extra,
            ],
        );
        assert_eq!(read_from(&request), Some(Action::Mistake(mistake)));
    }
}
