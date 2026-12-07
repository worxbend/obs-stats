//! The configuration schema and its validation rules.
//!
//! Every field has a default, so an empty file — or no file at all — is a
//! valid configuration that talks to a stock OBS on localhost.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Bounds on the poll cadence.
///
/// Below 100 ms OBS spends more time answering than rendering; above a minute
/// the sparklines stop being live data.
pub const MIN_POLL_INTERVAL_MS: u64 = 100;
pub const MAX_POLL_INTERVAL_MS: u64 = 60_000;

/// Bounds on the retained history window, in seconds.
pub const MIN_HISTORY_SECONDS: u64 = 10;
pub const MAX_HISTORY_SECONDS: u64 = 3600;

/// Refuse absurd passwords early rather than hashing them.
pub const MAX_PASSWORD_LENGTH: usize = 512;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub connection: ConnectionConfig,
    pub ui: UiConfig,
    pub alerts: AlertsConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectionConfig {
    pub host: String,
    pub port: u16,
    /// Dial `wss://` instead of `ws://`.
    ///
    /// obs-websocket itself only serves plain `ws://`, so this is for an OBS
    /// reached through a TLS-terminating proxy or tunnel.
    pub tls: bool,
    /// PKCS#12 client certificate presented on `wss://`. Empty presents none.
    ///
    /// Ignored when [`ConnectionConfig::tls`] is false.
    pub client_certificate_file: String,
    /// Name of the environment variable holding the PKCS#12 password.
    ///
    /// Empty means the store has no password. The password itself is never a
    /// config field. Ignored when [`ConnectionConfig::tls`] is false, and when
    /// no certificate file is set.
    pub client_certificate_password_env: String,
    /// SHA-256 fingerprints of relay leaf certificates (`sha256:` + 64 hex digits).
    ///
    /// Empty keeps the system trust store. A non-empty list accepts only those
    /// leaves, including a self-signed relay certificate. Ignored when
    /// [`ConnectionConfig::tls`] is false.
    pub relay_fingerprints: Vec<String>,
    /// Name of the environment variable holding the OBS WebSocket password.
    ///
    /// The password itself is deliberately not a config field: this file is
    /// meant to be safe to commit and to paste into a bug report.
    pub password_env: String,
    pub connect_timeout_ms: u64,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 4455,
            tls: false,
            client_certificate_file: String::new(),
            client_certificate_password_env: String::new(),
            relay_fingerprints: Vec::new(),
            password_env: "OBS_WEBSOCKET_PASSWORD".to_string(),
            connect_timeout_ms: 3000,
        }
    }
}

impl ConnectionConfig {
    /// The `ws://host:port` URL this config points at, or `wss://` with `tls`.
    pub fn url(&self) -> String {
        let scheme = if self.tls { "wss" } else { "ws" };
        // IPv6 literals need bracketing before the port separator.
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("{scheme}://[{}]:{}", self.host, self.port)
        } else {
            format!("{scheme}://{}:{}", self.host, self.port)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    /// Name of a built-in theme from `tui::theme::THEMES`.
    ///
    /// Matched ignoring case and treating `-` and `_` as the same character,
    /// so `Tokyo Night`, `tokyo-night` and `tokyo_night` all select the same
    /// theme. An unrecognised name falls back to the first built-in rather
    /// than failing to start.
    pub theme: String,
    /// How often the hot metrics are polled.
    pub poll_interval_ms: u64,
    /// How much history the sparklines and charts retain.
    pub history_seconds: u64,
    /// Draw Unicode block glyphs and rounded borders. Disable for a TTY.
    pub unicode: bool,
    /// Prefix tab-strip entries and help-overlay headings with `View::icon`.
    ///
    /// This is not a panel column: turning it off shortens those labels
    /// rather than removing a field from any table.
    pub show_icons: bool,
    /// Enable mouse selection and scrolling.
    pub mouse: bool,
    /// Which view is focused at startup.
    pub start_view: String,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "grafana".to_string(),
            poll_interval_ms: 1000,
            history_seconds: 120,
            unicode: true,
            show_icons: true,
            mouse: true,
            start_view: "overview".to_string(),
        }
    }
}

/// Bounds on the alert thresholds.
pub const MIN_ALERT_WINDOW_SECONDS: u64 = 1;
pub const MAX_ALERT_WINDOW_SECONDS: u64 = 600;
pub const MAX_ALERT_COOLDOWN_SECONDS: u64 = 3600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AlertsConfig {
    /// Detect frame loss at all. Turning this off also silences notifications.
    pub enabled: bool,
    /// Send a desktop notification as well as showing the in-app banner.
    pub desktop: bool,
    /// Frames that must be lost within the window before alerting.
    pub min_frames: u64,
    /// How far back to count losses, in seconds.
    pub window_seconds: u64,
    /// Minimum gap between two alerts about the same cause, in seconds.
    pub cooldown_seconds: u64,
}

impl Default for AlertsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            desktop: true,
            min_frames: 3,
            window_seconds: 10,
            cooldown_seconds: 60,
        }
    }
}

impl AlertsConfig {
    /// The runtime form used by the detector.
    pub fn to_alert_config(&self) -> crate::metrics::AlertConfig {
        crate::metrics::AlertConfig {
            enabled: self.enabled,
            min_frames: self.min_frames,
            window: std::time::Duration::from_secs(self.window_seconds),
            cooldown: std::time::Duration::from_secs(self.cooldown_seconds),
        }
    }

    /// Reject a rolling window or cooldown outside the supported range.
    fn validate(&self) -> Result<()> {
        if !(MIN_ALERT_WINDOW_SECONDS..=MAX_ALERT_WINDOW_SECONDS).contains(&self.window_seconds) {
            return Err(Error::ConfigInvalid(format!(
                "alerts.window_seconds must be between {MIN_ALERT_WINDOW_SECONDS} and {MAX_ALERT_WINDOW_SECONDS}"
            )));
        }
        if self.cooldown_seconds > MAX_ALERT_COOLDOWN_SECONDS {
            return Err(Error::ConfigInvalid(format!(
                "alerts.cooldown_seconds must be at most {MAX_ALERT_COOLDOWN_SECONDS}"
            )));
        }
        Ok(())
    }
}

impl ConnectionConfig {
    /// Reject anything that would make [`ConnectionConfig::url`] produce a
    /// URL that cannot be dialled.
    fn validate(&self) -> Result<()> {
        if self.host.trim().is_empty() {
            return Err(Error::ConfigInvalid(
                "connection.host must not be empty".into(),
            ));
        }
        if self
            .host
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(Error::ConfigInvalid(
                "connection.host must not contain control or whitespace characters".into(),
            ));
        }
        if self.host.contains('/') {
            return Err(Error::ConfigInvalid(
                "connection.host must be a bare host, not a URL".into(),
            ));
        }
        if self.port == 0 {
            return Err(Error::ConfigInvalid(
                "connection.port must be in range 1-65535".into(),
            ));
        }
        if self.connect_timeout_ms == 0 {
            return Err(Error::ConfigInvalid(
                "connection.connect_timeout_ms must be positive".into(),
            ));
        }
        if !self.password_env.is_empty() && !is_env_name(&self.password_env) {
            return Err(Error::ConfigInvalid(format!(
                "connection.password_env is not a valid environment variable name: {}",
                self.password_env
            )));
        }
        if !self.client_certificate_password_env.is_empty()
            && !is_env_name(&self.client_certificate_password_env)
        {
            return Err(Error::ConfigInvalid(
                "connection.client_certificate_password_env is not a valid environment variable name"
                    .into(),
            ));
        }
        if self
            .relay_fingerprints
            .iter()
            .any(|pin| parse_relay_fingerprint(pin).is_none())
        {
            return Err(Error::ConfigInvalid(
                "connection.relay_fingerprints entries must be sha256: plus 64 hex digits".into(),
            ));
        }
        Ok(())
    }
}

impl UiConfig {
    /// Reject cadences outside the supported range, and names that do not
    /// resolve to a real theme or view.
    fn validate(&self) -> Result<()> {
        if !(MIN_POLL_INTERVAL_MS..=MAX_POLL_INTERVAL_MS).contains(&self.poll_interval_ms) {
            return Err(Error::ConfigInvalid(format!(
                "ui.poll_interval_ms must be between {MIN_POLL_INTERVAL_MS} and {MAX_POLL_INTERVAL_MS}"
            )));
        }
        if !(MIN_HISTORY_SECONDS..=MAX_HISTORY_SECONDS).contains(&self.history_seconds) {
            return Err(Error::ConfigInvalid(format!(
                "ui.history_seconds must be between {MIN_HISTORY_SECONDS} and {MAX_HISTORY_SECONDS}"
            )));
        }
        if crate::tui::theme::find(&self.theme).is_none() {
            return Err(Error::ConfigInvalid(format!(
                "ui.theme '{}' is not a known theme; run `obs-stats themes` to list them",
                self.theme
            )));
        }
        if crate::tui::view::View::from_id(&self.start_view).is_none() {
            return Err(Error::ConfigInvalid(format!(
                "ui.start_view '{}' is not a known view",
                self.start_view
            )));
        }
        Ok(())
    }
}

impl Config {
    /// Check every invariant the rest of the program relies on.
    ///
    /// Returns the *first* problem found, phrased with the config key so the
    /// user knows exactly which line to edit. The `?`s below preserve that
    /// order: connection, then ui, then alerts.
    pub fn validate(&self) -> Result<()> {
        self.connection.validate()?;
        self.ui.validate()?;
        self.alerts.validate()?;
        Ok(())
    }
}

const FINGERPRINT_PREFIX: &str = "sha256:";
const FINGERPRINT_HEX_LEN: usize = 64;

/// `sha256:` plus 64 hex digits. The prefix and the hex digits ignore case.
pub(crate) fn parse_relay_fingerprint(text: &str) -> Option<[u8; 32]> {
    if text.len() != FINGERPRINT_PREFIX.len() + FINGERPRINT_HEX_LEN
        || !text[..FINGERPRINT_PREFIX.len()].eq_ignore_ascii_case(FINGERPRINT_PREFIX)
    {
        return None;
    }
    let hex = &text[FINGERPRINT_PREFIX.len()..];
    let mut pin = [0u8; 32];
    for (index, byte) in pin.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(pin)
}

/// Whether `name` is a POSIX-shaped environment variable name.
fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        Config::default()
            .validate()
            .expect("defaults must validate");
    }

    #[test]
    fn defaults_point_at_a_stock_local_obs() {
        let config = Config::default();
        assert_eq!(config.connection.url(), "ws://127.0.0.1:4455");
        assert_eq!(config.connection.password_env, "OBS_WEBSOCKET_PASSWORD");
        assert_eq!(config.ui.theme, "grafana");
    }

    #[test]
    fn ipv6_hosts_are_bracketed_in_the_url() {
        let config = ConnectionConfig {
            host: "::1".to_string(),
            ..ConnectionConfig::default()
        };
        assert_eq!(config.url(), "ws://[::1]:4455");

        let already = ConnectionConfig {
            host: "[::1]".to_string(),
            ..ConnectionConfig::default()
        };
        assert_eq!(already.url(), "ws://[::1]:4455");
    }

    #[test]
    fn tls_switches_the_url_scheme_to_wss() {
        let config = ConnectionConfig {
            host: "::1".to_string(),
            tls: true,
            ..ConnectionConfig::default()
        };
        assert_eq!(config.url(), "wss://[::1]:4455");
    }

    fn invalid(mutate: impl FnOnce(&mut Config)) -> String {
        let mut config = Config::default();
        mutate(&mut config);
        config
            .validate()
            .expect_err("expected validation to fail")
            .to_string()
    }

    #[test]
    fn rejects_an_empty_host() {
        assert!(invalid(|c| c.connection.host = "  ".into()).contains("connection.host"));
    }

    #[test]
    fn rejects_a_host_that_is_really_a_url() {
        assert!(invalid(|c| c.connection.host = "ws://127.0.0.1".into()).contains("bare host"));
    }

    #[test]
    fn rejects_control_characters_in_the_host() {
        assert!(invalid(|c| c.connection.host = "local\nhost".into()).contains("control"));
    }

    #[test]
    fn rejects_a_zero_port_and_timeout() {
        assert!(invalid(|c| c.connection.port = 0).contains("connection.port"));
        assert!(invalid(|c| c.connection.connect_timeout_ms = 0).contains("connect_timeout_ms"));
    }

    #[test]
    fn rejects_a_malformed_password_env_name() {
        assert!(invalid(|c| c.connection.password_env = "1BAD".into()).contains("password_env"));
        assert!(
            invalid(|c| c.connection.password_env = "HAS SPACE".into()).contains("password_env")
        );
    }

    #[test]
    fn allows_an_empty_password_env_meaning_no_password() {
        let mut config = Config::default();
        config.connection.password_env = String::new();
        config.validate().expect("empty password_env is allowed");
    }

    #[test]
    fn a_config_that_omits_the_tls_material_keys_keeps_the_old_behavior() {
        let parsed: Config = serde_yaml::from_str(
            "connection:\n  host: 127.0.0.1\n  port: 4455\n  tls: false\n  password_env: OBS_WEBSOCKET_PASSWORD\n  connect_timeout_ms: 3000\n",
        )
        .unwrap();
        assert_eq!(parsed.connection, ConnectionConfig::default());
        assert_eq!(parsed.connection.url(), "ws://127.0.0.1:4455");
        assert!(parsed.connection.client_certificate_file.is_empty());
        assert!(parsed.connection.client_certificate_password_env.is_empty());
        assert!(parsed.connection.relay_fingerprints.is_empty());
    }

    #[test]
    fn rejects_a_relay_fingerprint_that_is_not_sha256() {
        assert!(
            invalid(|c| c.connection.relay_fingerprints = vec!["sha256:abcd".into()])
                .contains("relay_fingerprints")
        );
        assert!(
            invalid(|c| c.connection.relay_fingerprints = vec!["not-a-fingerprint".into()])
                .contains("relay_fingerprints")
        );
    }

    #[test]
    fn accepts_an_uppercase_relay_fingerprint_even_when_tls_is_off() {
        let mut config = Config::default();
        config.connection.tls = false;
        config.connection.relay_fingerprints = vec![format!("SHA256:{}", "AB".repeat(32))];
        config
            .validate()
            .expect("uppercase fingerprints are canonical hex");
    }

    #[test]
    fn rejects_a_malformed_client_certificate_password_env() {
        assert!(
            invalid(|c| c.connection.client_certificate_password_env = "1BAD".into())
                .contains("client_certificate_password_env")
        );
    }

    #[test]
    fn rejects_out_of_range_poll_and_history() {
        assert!(invalid(|c| c.ui.poll_interval_ms = 10).contains("poll_interval_ms"));
        assert!(invalid(|c| c.ui.poll_interval_ms = 120_000).contains("poll_interval_ms"));
        assert!(invalid(|c| c.ui.history_seconds = 1).contains("history_seconds"));
        assert!(invalid(|c| c.ui.history_seconds = 99_999).contains("history_seconds"));
    }

    #[test]
    fn alert_defaults_are_conservative() {
        let alerts = AlertsConfig::default();
        assert!(alerts.enabled && alerts.desktop);
        // One lost frame is background noise on many systems; three within ten
        // seconds is a real problem.
        assert_eq!(alerts.min_frames, 3);
        assert_eq!(alerts.window_seconds, 10);
        assert_eq!(alerts.cooldown_seconds, 60);
    }

    #[test]
    fn alert_config_converts_to_its_runtime_form() {
        let runtime = AlertsConfig::default().to_alert_config();
        assert!(runtime.enabled);
        assert_eq!(runtime.min_frames, 3);
        assert_eq!(runtime.window, std::time::Duration::from_secs(10));
        assert_eq!(runtime.cooldown, std::time::Duration::from_secs(60));
    }

    #[test]
    fn rejects_out_of_range_alert_thresholds() {
        assert!(invalid(|c| c.alerts.window_seconds = 0).contains("window_seconds"));
        assert!(invalid(|c| c.alerts.window_seconds = 99_999).contains("window_seconds"));
        assert!(invalid(|c| c.alerts.cooldown_seconds = 99_999).contains("cooldown_seconds"));
    }

    #[test]
    fn a_zero_cooldown_is_allowed_for_testing_alerts() {
        let mut config = Config::default();
        config.alerts.cooldown_seconds = 0;
        config.validate().expect("no cooldown is a valid choice");
    }

    #[test]
    fn rejects_unknown_theme_and_view() {
        assert!(invalid(|c| c.ui.theme = "nope".into()).contains("not a known theme"));
        assert!(invalid(|c| c.ui.start_view = "nope".into()).contains("not a known view"));
    }

    #[test]
    fn env_name_shapes() {
        assert!(is_env_name("OBS_WEBSOCKET_PASSWORD"));
        assert!(is_env_name("_private"));
        assert!(is_env_name("A1"));
        assert!(!is_env_name(""));
        assert!(!is_env_name("1A"));
        assert!(!is_env_name("A-B"));
        assert!(!is_env_name("A B"));
    }

    #[test]
    fn round_trips_through_yaml() {
        let config = Config::default();
        let yaml = serde_yaml::to_string(&config).unwrap();
        let parsed: Config = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(config, parsed);
    }

    #[test]
    fn partial_yaml_fills_in_defaults() {
        let parsed: Config = serde_yaml::from_str("ui:\n  theme: nord\n").unwrap();
        assert_eq!(parsed.ui.theme, "nord");
        assert_eq!(parsed.ui.poll_interval_ms, 1000);
        assert_eq!(parsed.connection, ConnectionConfig::default());
    }

    #[test]
    fn unknown_keys_are_rejected_rather_than_silently_ignored() {
        let error = serde_yaml::from_str::<Config>("ui:\n  thmee: nord\n")
            .expect_err("typo must not be silently accepted");
        assert!(error.to_string().contains("thmee"), "{error}");
    }
}
