use std::path::PathBuf;

use kameo::actor::Spawn;

use super::*;

fn configured() -> Config {
    let path = |name: &str| {
        PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("set {name} to run this test")))
    };
    Config {
        model: path("ARBOTERS_NATURAL_LANGUAGE__MODEL"),
        onnx_runtime: path("ARBOTERS_NATURAL_LANGUAGE__ONNX_RUNTIME"),
        threads: std::num::NonZeroUsize::new(4),
        confidence: Probability::default(),
    }
}

#[tokio::test]
#[ignore = "needs the model and ONNX Runtime: set ARBOTERS_NATURAL_LANGUAGE__MODEL and __ONNX_RUNTIME"]
async fn commands_are_read_with_their_event_and_arguments() {
    use Argument::{Player, SubscriptionId};
    let natural_language = NaturalLanguage::spawn(NaturalLanguage::load(&configured()).unwrap());
    let cases = [
        (
            "what version are you running?",
            Intent::Version,
            None,
            vec![],
        ),
        (
            "can u tell me when PawnKnight gets scheduled",
            Intent::Tell,
            Some(Event::Scheduled),
            vec![(Player, "PawnKnight")],
        ),
        (
            "What is the_bishop rated?",
            Intent::Rating,
            None,
            vec![(Player, "the_bishop")],
        ),
        (
            "stop #9 pls 🚫",
            Intent::SubscriptionRemove,
            None,
            vec![(SubscriptionId, "#9")],
        ),
        (
            "ping me when knight42’s game starts",
            Intent::Tell,
            Some(Event::Starts),
            vec![(Player, "knight42")],
        ),
    ];
    for (text, intent, event, arguments) in cases {
        let reading = natural_language
            .ask(ReadCommand(CommandText::new(text)))
            .await
            .unwrap();
        assert_eq!(reading.commands[0].intent, intent, "{text:?}");
        if intent == Intent::SubscriptionRemove {
            assert_eq!(reading.confident(), Some(intent));
        }
        assert_eq!(reading.event, event, "{text:?}");
        let found: Vec<(Argument, &str)> = reading
            .arguments
            .iter()
            .map(|found| (found.argument, found.text.as_str()))
            .collect();
        assert_eq!(found, arguments, "{text:?}");
    }

    let config = configured();
    let labels = labels::Labels::read(&config.model.join("labels.json")).unwrap();
    let tokenizer = tokenizers::Tokenizer::from_file(config.model.join("tokenizer.json")).unwrap();
    let mut text = String::from("help");
    for limit in [model::MAX_COMMAND_TOKENS, model::MAX_COMMAND_TOKENS + 1] {
        while text::Line::new(&tokenizer, &labels.prefix, &text)
            .unwrap()
            .ids()
            .len()
            < limit
        {
            text.push_str(" hello");
        }
        assert_eq!(
            text::Line::new(&tokenizer, &labels.prefix, &text)
                .unwrap()
                .ids()
                .len(),
            limit
        );
        let reading = natural_language
            .ask(ReadCommand(CommandText::new(&text)))
            .await
            .unwrap();
        assert_eq!(
            reading.commands.is_empty(),
            limit > model::MAX_COMMAND_TOKENS
        );
    }
    let next = natural_language
        .ask(ReadCommand(CommandText::new("stop #9 pls 🚫")))
        .await
        .unwrap();
    assert_eq!(next.confident(), Some(Intent::SubscriptionRemove));
}
