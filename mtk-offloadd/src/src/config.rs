// SPDX-License-Identifier: GPL-3.0-only
//! `/etc/config/mtk_offload` UCI subset parser.
//!
//! We intentionally do not depend on the `uci` CLI or libuci: this daemon must
//! keep working when the config is being rewritten by LuCI (atomic rename) and
//! must not fork a process every poll tick.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub usb_offload: bool,
    pub wifi_offload: bool,
    pub ppe_offload: bool,
    pub ethtool_offloads: bool,
    pub poll_interval_ms: u64,
    pub hnat_debugfs: String,
    pub usb_prefixes: Vec<String>,
    pub wifi_prefixes: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            usb_offload: true,
            wifi_offload: true,
            ppe_offload: true,
            ethtool_offloads: true,
            poll_interval_ms: 1500,
            hnat_debugfs: "/sys/kernel/debug/hnat".into(),
            usb_prefixes: vec!["usb".into(), "wwan".into(), "rndis".into()],
            wifi_prefixes: vec!["ra".into(), "rax".into(), "wlan".into()],
        }
    }
}

impl Config {
    pub fn load(path: &str) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        // `list` options replace the built-in default list once at least one
        // entry has been seen; otherwise a user with `list usb_prefix usb`
        // would unexpectedly lose the other defaults.
        let mut usb_list_seen = false;
        let mut wifi_list_seen = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut it = line.splitn(3, char::is_whitespace);
            let kind = it.next().unwrap_or("");
            let key = it.next().unwrap_or("").trim();
            let value_raw = it.next().unwrap_or("").trim();
            let value = unquote(value_raw);
            match kind {
                "option" => match key {
                    "enabled" => cfg.enabled = as_bool(&value, true),
                    "usb_offload" => cfg.usb_offload = as_bool(&value, true),
                    "wifi_offload" => cfg.wifi_offload = as_bool(&value, true),
                    "ppe_offload" => cfg.ppe_offload = as_bool(&value, true),
                    "ethtool_offloads" => cfg.ethtool_offloads = as_bool(&value, true),
                    "poll_interval_ms" => {
                        if let Ok(v) = value.parse::<u64>() {
                            cfg.poll_interval_ms = v.clamp(200, 60_000);
                        }
                    }
                    "hnat_debugfs" if !value.is_empty() => cfg.hnat_debugfs = value,
                    _ => {}
                },
                "list" => match key {
                    "usb_prefix" | "usb_prefixes" => {
                        if !usb_list_seen {
                            cfg.usb_prefixes.clear();
                            usb_list_seen = true;
                        }
                        if !value.is_empty() {
                            cfg.usb_prefixes.push(value);
                        }
                    }
                    "wifi_prefix" | "wifi_prefixes" => {
                        if !wifi_list_seen {
                            cfg.wifi_prefixes.clear();
                            wifi_list_seen = true;
                        }
                        if !value.is_empty() {
                            cfg.wifi_prefixes.push(value);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        cfg
    }
}

fn unquote(s: &str) -> String {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 {
        let a = bytes[0] as char;
        let b = bytes[bytes.len() - 1] as char;
        if (a == '\'' && b == '\'') || (a == '"' && b == '"') {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

fn as_bool(s: &str, default: bool) -> bool {
    match s.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "enabled" => true,
        "0" | "false" | "no" | "off" | "disabled" => false,
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uci_options_and_lists() {
        let cfg = Config::parse(
            r#"
            config mtk-offload 'main'
                option enabled '1'
                option usb_offload '0'
                option poll_interval_ms '10'
                option hnat_debugfs "/sys/kernel/debug/hnat"
                list usb_prefix 'usb'
                list usb_prefix 'wwan'
                list wifi_prefix 'rax'
            "#,
        );
        assert!(cfg.enabled);
        assert!(!cfg.usb_offload);
        assert!(cfg.wifi_offload);
        assert_eq!(cfg.poll_interval_ms, 200);
        assert_eq!(cfg.usb_prefixes, vec!["usb", "wwan"]);
        assert_eq!(cfg.wifi_prefixes, vec!["rax"]);
    }

    #[test]
    fn empty_or_garbage_keeps_defaults() {
        let cfg = Config::parse("# nothing\noption enabled maybe\n");
        assert_eq!(cfg, Config::default());
    }
}
