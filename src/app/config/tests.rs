use std::time::Duration;

use figment::Jail;

use super::*;
use crate::app::telemetry::LogFormat;

#[expect(clippy::result_large_err)]
fn in_clean_environment(test: impl FnOnce(&mut Jail)) {
    Jail::expect_with(|jail| {
        jail.clear_env();
        test(jail);
        Ok(())
    });
}

fn load(jail: &mut Jail) -> Result<Config, Box<figment::Error>> {
    jail.set_env("ARBOTERS_DATABASE__URL", "postgres://localhost/arboters");
    jail.set_env("ARBOTERS_HELTOUR__BASE_URL", "https://heltour.example/api/");
    jail.set_env("ARBOTERS_HELTOUR__TOKEN", "secret");
    jail.set_env(
        "ARBOTERS_ZULIP__SITE",
        "https://chess.zulipchat.example.com",
    );
    jail.set_env(
        "ARBOTERS_ZULIP__EMAIL",
        "arboters@chess.zulipchat.example.com",
    );
    jail.set_env("ARBOTERS_ZULIP__API_KEY", "secret");
    Config::from_env()
}

#[test]
fn with_only_the_required_variables_set_every_other_setting_takes_its_default() {
    in_clean_environment(|jail| {
        let config = load(jail).unwrap();
        assert!(config.http.host.is_loopback());
        assert_eq!(config.http.port, 8080);
        assert_eq!(config.lichess.base_url.as_str(), "https://lichess.org/");
        assert_eq!(config.heltour_sync.refresh_interval, Duration::from_mins(5));
        assert_eq!(config.game_recheck.interval, Duration::from_mins(15));
        assert_eq!(config.telemetry.log_format, LogFormat::Json);
        assert!(!config.league_games.report);
        assert!(config.natural_language.is_none());
    });
}

#[test]
fn heltour_has_no_default_location() {
    in_clean_environment(|jail| {
        jail.set_env("ARBOTERS_DATABASE__URL", "postgres://localhost/arboters");
        jail.set_env(
            "ARBOTERS_ZULIP__SITE",
            "https://chess.zulipchat.example.com",
        );
        jail.set_env(
            "ARBOTERS_ZULIP__EMAIL",
            "arboters@chess.zulipchat.example.com",
        );
        jail.set_env("ARBOTERS_ZULIP__API_KEY", "secret");
        assert!(Config::from_env().is_err());
    });
}

#[test]
fn the_variables_deployments_set_are_recognized() {
    in_clean_environment(|jail| {
        jail.set_env("ARBOTERS_HTTP__HOST", "0.0.0.0");
        jail.set_env("ARBOTERS_HTTP__PORT", "8080");
        jail.set_env("ARBOTERS_TELEMETRY__LOG_FORMAT", "pretty");
        jail.set_env("ARBOTERS_LICHESS__TOKEN", "lip_secret");
        jail.set_env("ARBOTERS_STATUS__CHANNEL", "arboters-status");
        jail.set_env("ARBOTERS_LEAGUE_GAMES__REPORT", "true");
        jail.set_env("ARBOTERS_NATURAL_LANGUAGE__MODEL", "/nix/store/model");
        jail.set_env(
            "ARBOTERS_NATURAL_LANGUAGE__ONNX_RUNTIME",
            "/nix/store/onnxruntime/lib/libonnxruntime.so",
        );
        assert!(load(jail).unwrap().natural_language.is_some());
    });
}

#[test]
fn disabling_natural_language_works_with_or_without_model_paths() {
    in_clean_environment(|jail| {
        jail.set_env("ARBOTERS_NATURAL_LANGUAGE__ENABLED", "false");
        assert!(load(jail).unwrap().natural_language.is_none());
        jail.set_env("ARBOTERS_NATURAL_LANGUAGE__MODEL", "/missing/model");
        jail.set_env(
            "ARBOTERS_NATURAL_LANGUAGE__ONNX_RUNTIME",
            "/missing/runtime",
        );
        assert!(load(jail).unwrap().natural_language.is_none());
        jail.set_env("ARBOTERS_NATURAL_LANGUAGE__ENABLED", "true");
        assert!(load(jail).unwrap().natural_language.is_some());
    });
}

#[test]
fn enabling_natural_language_requires_both_model_paths() {
    in_clean_environment(|jail| {
        jail.set_env("ARBOTERS_NATURAL_LANGUAGE__ENABLED", "true");
        assert!(load(jail).is_err());
        jail.set_env("ARBOTERS_NATURAL_LANGUAGE__MODEL", "/model");
        assert!(load(jail).is_err());
    });
}

#[test]
fn a_misspelled_variable_in_any_section_is_rejected() {
    for misspelled in [
        "ARBOTERS_HTTPS__PORT",
        "ARBOTERS_HTTP__PROT",
        "ARBOTERS_DATABASE__URI",
        "ARBOTERS_LICHESS__TOKN",
        "ARBOTERS_LICHESS__STREAM__MAX_BACKOF",
        "ARBOTERS_HELTOUR__TOKN",
        "ARBOTERS_HELTOUR_SYNC__REFRESH",
        "ARBOTERS_TELEMETRY__FORMAT",
        "ARBOTERS_STATUS__CHANEL",
    ] {
        in_clean_environment(|jail| {
            jail.set_env(misspelled, "1");
            assert!(load(jail).is_err(), "{misspelled} was accepted");
        });
    }
}

#[test]
fn the_status_topic_cannot_be_configured_because_each_instance_names_its_own() {
    in_clean_environment(|jail| {
        jail.set_env("ARBOTERS_STATUS__CHANNEL", "arboters-status");
        jail.set_env("ARBOTERS_STATUS__TOPIC", "arboters");
        assert!(load(jail).is_err(), "ARBOTERS_STATUS__TOPIC was accepted");
    });
}

#[test]
fn a_response_waits_five_seconds_before_it_fires_again_unless_configured_otherwise() {
    in_clean_environment(|jail| {
        assert_eq!(
            load(jail).unwrap().responses.cooldown,
            Duration::from_secs(5)
        );
        jail.set_env("ARBOTERS_RESPONSES__COOLDOWN", "2m");
        assert_eq!(
            load(jail).unwrap().responses.cooldown,
            Duration::from_mins(2)
        );
    });
}
