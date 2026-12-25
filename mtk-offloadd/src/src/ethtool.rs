// SPDX-License-Identifier: GPL-3.0-only
//! `ethtool -k/-K` wrapper for USB netdev device-level offloads.
//!
//! Only features that ethtool actually exposes and marks as changeable are
//! touched; fixed features are left alone. This mirrors the repo's existing
//! `99-mtwifi-usb-offload` policy but implements the decision in Rust.

use std::process::Command;

pub const FEATURES: &[(&str, &str)] = &[
    ("rx-checksumming", "rx"),
    ("tx-checksumming", "tx"),
    ("scatter-gather", "sg"),
    ("tcp-segmentation-offload", "tso"),
    ("generic-segmentation-offload", "gso"),
    ("generic-receive-offload", "gro"),
    ("large-receive-offload", "lro"),
    ("rx-vlan-offload", "rxvlan"),
    ("tx-vlan-offload", "txvlan"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feature {
    pub long: String,
    pub short: String,
    pub on: bool,
    pub fixed: bool,
}

impl Feature {
    pub fn desired(&self) -> bool {
        !self.fixed && !self.on
    }
}

pub fn parse_features(output: &str) -> Vec<Feature> {
    let mut out = Vec::new();
    for line in output.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let Some((_, short)) = FEATURES.iter().find(|(long, _)| *long == name) else {
            continue;
        };
        let value = value.trim();
        let fixed = value.contains("[fixed]");
        let on = value.starts_with("on");
        out.push(Feature {
            long: name.to_string(),
            short: (*short).to_string(),
            on,
            fixed,
        });
    }
    out
}

/// Build the `ethtool -K <if> ...` argument list (without `-K <if>`).
pub fn plan_args(features: &[Feature]) -> Vec<String> {
    let mut args = Vec::new();
    for f in features {
        if f.desired() {
            args.push(f.short.clone());
            args.push("on".into());
        }
    }
    args
}

pub fn read_features(iface: &str) -> Result<Vec<Feature>, String> {
    let out = Command::new("ethtool")
        .arg("-k")
        .arg(iface)
        .output()
        .map_err(|e| format!("执行 ethtool -k {iface} 失败: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ethtool -k {iface} 失败: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(parse_features(&String::from_utf8_lossy(&out.stdout)))
}

pub fn apply(iface: &str) -> Result<Vec<String>, String> {
    let features = read_features(iface)?;
    let args = plan_args(&features);
    if args.is_empty() {
        return Ok(Vec::new());
    }
    let out = Command::new("ethtool")
        .arg("-K")
        .arg(iface)
        .args(&args)
        .output()
        .map_err(|e| format!("执行 ethtool -K {iface} 失败: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ethtool -K {iface} 失败: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut changed = Vec::new();
    for pair in args.chunks(2) {
        if pair.len() == 2 {
            changed.push(pair[0].clone());
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_skips_fixed_or_already_on() {
        let out = "rx-checksumming: on\n\
                   tx-checksumming: off\n\
                   scatter-gather: off [fixed]\n\
                   tcp-segmentation-offload: off [fixed]\n\
                   generic-receive-offload: on\n\
                   unrelated-feature: off\n";
        let feats = parse_features(out);
        assert_eq!(feats.len(), 5);
        let args = plan_args(&feats);
        assert_eq!(args, vec!["tx", "on"]);
    }
}
