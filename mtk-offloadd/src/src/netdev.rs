// SPDX-License-Identifier: GPL-3.0-only
//! Netdev discovery and classification from sysfs.

use crate::config::Config;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Usb,
    Wifi,
    Ethernet,
    Loopback,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetDev {
    pub name: String,
    pub kind: Kind,
    pub driver: Option<String>,
    pub speed_mbps: Option<u32>,
    pub operstate: String,
    pub device_path: Option<String>,
}

pub fn discover() -> Vec<NetDev> {
    discover_in(Path::new("/sys/class/net"), &Config::default())
}

pub fn discover_in(root: &Path, cfg: &Config) -> Vec<NetDev> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let base = entry.path();
        let device = fs::canonicalize(base.join("device")).ok();
        let device_path = device.as_ref().map(|p| p.to_string_lossy().to_string());
        let has_wireless = base.join("phy80211").exists() || base.join("wireless").exists();
        let kind = classify(&name, device_path.as_deref(), has_wireless, cfg);
        let driver = fs::read_link(base.join("device/driver"))
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()));
        let speed_mbps = fs::read_to_string(base.join("speed"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        let operstate = fs::read_to_string(base.join("operstate"))
            .unwrap_or_else(|_| "unknown".into())
            .trim()
            .to_string();
        out.push(NetDev {
            name,
            kind,
            driver,
            speed_mbps,
            operstate,
            device_path,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn classify(name: &str, device_path: Option<&str>, has_wireless: bool, cfg: &Config) -> Kind {
    if name == "lo" {
        return Kind::Loopback;
    }
    if has_wireless
        || cfg
            .wifi_prefixes
            .iter()
            .any(|p| !p.is_empty() && name.starts_with(p))
    {
        return Kind::Wifi;
    }
    let path_has_usb = device_path
        .map(|p| p.split('/').any(|part| part.starts_with("usb")))
        .unwrap_or(false);
    if path_has_usb
        || cfg
            .usb_prefixes
            .iter()
            .any(|p| !p.is_empty() && name.starts_with(p))
    {
        return Kind::Usb;
    }
    if device_path.is_some() {
        Kind::Ethernet
    } else {
        Kind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config::default()
    }

    #[test]
    fn classifies_usb_wifi_and_lan() {
        let c = cfg();
        assert_eq!(Kind::Loopback, classify("lo", None, false, &c));
        assert_eq!(
            Kind::Usb,
            classify(
                "wwan0",
                Some("/sys/devices/platform/usb1/1-1/net/wwan0"),
                false,
                &c
            )
        );
        assert_eq!(Kind::Usb, classify("usb0", None, false, &c));
        assert_eq!(Kind::Wifi, classify("rax0", None, false, &c));
        assert_eq!(
            Kind::Wifi,
            classify(
                "wlan0",
                Some("/sys/devices/pci0000:00/0000:00:00.0"),
                true,
                &c
            )
        );
        assert_eq!(
            Kind::Ethernet,
            classify("lan1", Some("/sys/devices/platform/soc"), false, &c)
        );
    }
}
