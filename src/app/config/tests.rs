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
    jail.set_env(
        "ARBOTERS_ACCOUNTS__PUBLIC_URL",
        "https://arboters.example.com/",
    );
    jail.set_env(
        "ARBOTERS_ACCOUNTS__LICHESS_CLIENT_ID",
        "arboters.example.com",
    );
    Config::from_env()
}

#[test]
fn with_only_the_required_variables_set_every_other_setting_takes_its_default() {
    in_clean_environment(|jail| {
        let config = load(jail).unwrap();
        assert!(config.http.host.is_loopback());
        assert_eq!(config.http.port, 8080);
        assert_eq!(config.lichess.base_url.as_str(), "https://lichess.org/");
        assert_eq!(config.heltour.update_timeout, Duration::from_secs(30));
        assert_eq!(config.heltour.update_retries, 5);
        assert_eq!(
            config.heltour.update_initial_backoff,
            Duration::from_secs(1)
        );
        assert_eq!(config.heltour_sync.refresh_interval, Duration::from_mins(5));
        assert_eq!(config.game_recheck.interval, Duration::from_mins(15));
        assert_eq!(config.telemetry.log_format, LogFormat::Json);
        assert!(!config.league_games.report);
        assert_eq!(config.accounts.link_lifetime, Duration::from_mins(15));
        assert_eq!(
            config.commands.confirmation_lifetime,
            Duration::from_hours(1)
        );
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
fn account_pages_have_no_default_public_url_or_lichess_client_id() {
    for (set, value) in [
        (
            "ARBOTERS_ACCOUNTS__PUBLIC_URL",
            "https://arboters.example.com/",
        ),
        (
            "ARBOTERS_ACCOUNTS__LICHESS_CLIENT_ID",
            "arboters.example.com",
        ),
    ] {
        in_clean_environment(|jail| {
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
            jail.set_env(set, value);
            assert!(Config::from_env().is_err(), "only {set} was enough");
        });
    }
}

#[test]
fn the_variables_deployments_set_are_recognized() {
    in_clean_environment(|jail| {
        jail.set_env("ARBOTERS_HTTP__HOST", "0.0.0.0");
        jail.set_env("ARBOTERS_HTTP__PORT", "8080");
        jail.set_env("ARBOTERS_ACCOUNTS__HOST", "0.0.0.0");
        jail.set_env("ARBOTERS_ACCOUNTS__PORT", "8081");
        jail.set_env("ARBOTERS_TELEMETRY__LOG_FORMAT", "pretty");
        jail.set_env("ARBOTERS_LICHESS__TOKEN", "lip_secret");
        jail.set_env("ARBOTERS_STATUS__CHANNEL", "arboters-status");
        jail.set_env("ARBOTERS_LEAGUE_GAMES__REPORT", "true");
        load(jail).unwrap();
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
        "ARBOTERS_HELTOUR__UPDATE_RETRIE",
        "ARBOTERS_HELTOUR_SYNC__REFRESH",
        "ARBOTERS_TELEMETRY__FORMAT",
        "ARBOTERS_STATUS__CHANEL",
        "ARBOTERS_ACCOUNTS__LINK_LIFETIM",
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

#[test]
fn response_bots_are_one_variable_naming_each_account() {
    in_clean_environment(|jail| {
        jail.set_env(
            "ARBOTERS_RESPONSE_BOTS",
            r#"{tips={email="tips-bot@chess.zulipchat.example.com",api_key="key"},quiz-2={email="quiz@chess.zulipchat.example.com",api_key="key"}}"#,
        );

        assert!(load(jail).is_ok());
    });
}

#[test]
fn a_response_bot_with_a_bad_name_or_another_bot_s_email_stops_startup() {
    for bots in [
        r#"{Tips={email="tips@chess.zulipchat.example.com",api_key="k"}}"#,
        r#"{"tips bot"={email="tips@chess.zulipchat.example.com",api_key="k"}}"#,
        r#"{tips={email="tips@chess.zulipchat.example.com",api_key="k"},quiz={email="tips@chess.zulipchat.example.com",api_key="k"}}"#,
    ] {
        in_clean_environment(|jail| {
            jail.set_env("ARBOTERS_RESPONSE_BOTS", bots);
            assert!(load(jail).is_err(), "{bots} was accepted");
        });
    }
}
