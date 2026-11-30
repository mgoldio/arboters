use serde_json::{Value, json};

use super::*;

fn labels() -> Value {
    json!({
        "commands": {"tell": {"events": ["starts"]}, "help": {"events": []}},
        "intents": ["help", "tell", "none"],
        "command_events": ["none", "starts"],
        "argument_tags": ["outside", "begins player", "inside player"],
        "lookahead": 4,
        "command_prefix": "@bot ",
        "trailing": ",.!?;",
    })
}

#[test]
fn each_output_means_the_label_at_its_place_in_labels_json() {
    let labels = Labels::parse(&labels().to_string()).unwrap();
    assert_eq!(
        labels.intents,
        [Intent::Help, Intent::Tell, Intent::NoCommand]
    );
    assert_eq!(
        labels.events,
        [EventSlot(None), EventSlot(Some(Event::Starts))]
    );
    assert_eq!(
        labels.argument_tags,
        [
            TagSlot(None),
            TagSlot(Some(Tag::Begins(Argument::Player))),
            TagSlot(Some(Tag::Inside(Argument::Player))),
        ]
    );
    assert_eq!(labels.events_of(Intent::Tell), [Event::Starts]);
    assert_eq!(labels.events_of(Intent::Help), []);
}

#[test]
fn a_label_arboters_does_not_know_is_refused() {
    let mut labels = labels();
    labels["intents"]
        .as_array_mut()
        .unwrap()
        .push(json!("tournament_info"));
    assert!(matches!(
        Labels::parse(&labels.to_string()),
        Err(LabelsError::Undecodable(_))
    ));
}
