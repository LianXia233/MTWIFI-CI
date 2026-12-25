// SPDX-License-Identifier: GPL-3.0-only
//! Human-readable and JSON status output.

use crate::config::Config;
use crate::ethtool;
use crate::hnat::Hnat;
use crate::netdev::{self, Kind, NetDev};
use crate::wifi;
use std::fs;
use std::io::{BufRead, BufReader};

pub fn conntrack_offloaded() -> Option<u64> {
    let file = fs::File::open("/proc/net/nf_conntrack").ok()?;
    let mut count = 0u64;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if line.contains("OFFLOAD") {
            count += 1;
        }
    }
    Some(count)
}

pub fn board_name() -> String {
    fs::read_to_string("/tmp/sysinfo/board_name")
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_bool(v: bool) -> &'static str {
    if v {
        "true"
    } else {
        "false"
    }
}

fn json_str_list(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|s| escape(s)).collect();
    format!("[{}]", inner.join(", "))
}

fn feature_map(iface: &str) -> Vec<(String, String)> {
    match ethtool::read_features(iface) {
        Ok(feats) => feats
            .into_iter()
            .map(|f| (f.long, if f.on { "on".into() } else { "off".into() }))
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn params_to_string(p: &std::collections::BTreeMap<String, String>) -> String {
    p.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",")
}

pub fn print_text(cfg: &Config) {
    let hnat = Hnat::new(&cfg.hnat_debugfs);
    let registered = hnat.registered();
    let external = hnat.external();
    println!("version={}", env!("CARGO_PKG_VERSION"));
    println!("board={}", board_name());
    println!("kernel={}", kernel_release());
    println!("enabled={}", u8::from(cfg.enabled));
    println!("usb_offload={}", u8::from(cfg.usb_offload));
    println!("wifi_offload={}", u8::from(cfg.wifi_offload));
    println!("ppe_offload={}", u8::from(cfg.ppe_offload));
    println!("ethtool_offloads={}", u8::from(cfg.ethtool_offloads));
    println!("hnat_debugfs={}", cfg.hnat_debugfs);
    println!("hnat_control={}", hnat.control());
    println!("ppe_available={}", u8::from(hnat.available()));
    println!(
        "hnat_version={}",
        hnat.version().unwrap_or_else(|| "unknown".into())
    );
    println!("hnat_whnat_writable={}", u8::from(hnat.writable()));
    let reg_list: Vec<String> = registered.iter().cloned().collect();
    println!("hnat_registered={}", reg_list.join(","));
    println!("hnat_external={}", external.join(","));
    for d in netdev::discover() {
        match d.kind {
            Kind::Usb => {
                let feats = feature_map(&d.name);
                let feat_s = feats
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(",");
                println!(
                    "usb_netdev={} driver={} speed_mbps={} operstate={} hnat={} offloads={}",
                    d.name,
                    d.driver.as_deref().unwrap_or("unknown"),
                    d.speed_mbps
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "unknown".into()),
                    d.operstate,
                    u8::from(registered.contains(&d.name)),
                    feat_s
                );
            }
            Kind::Wifi => {
                println!(
                    "wifi_netdev={} driver={} operstate={} hnat={}",
                    d.name,
                    d.driver.as_deref().unwrap_or("unknown"),
                    d.operstate,
                    u8::from(registered.contains(&d.name))
                );
            }
            _ => {}
        }
    }
    for m in wifi::read_modules() {
        println!(
            "wifi_module={} params={}",
            m.module,
            params_to_string(&m.params)
        );
    }
    for n in wifi::accel_debugfs_nodes() {
        println!("wifi_debugfs={n}");
    }
    if let Some(n) = conntrack_offloaded() {
        println!("offloaded_conntrack_entries={n}");
    }
}

pub fn print_json(cfg: &Config) {
    let hnat = Hnat::new(&cfg.hnat_debugfs);
    let registered = hnat.registered();
    let reg_list: Vec<String> = registered.iter().cloned().collect();
    let external = hnat.external();
    let devs = netdev::discover();
    let usb: Vec<&NetDev> = devs.iter().filter(|d| d.kind == Kind::Usb).collect();
    let wifis: Vec<&NetDev> = devs.iter().filter(|d| d.kind == Kind::Wifi).collect();
    let modules = wifi::read_modules();
    let nodes = wifi::accel_debugfs_nodes();
    let ct = conntrack_offloaded();

    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!(
        "  \"version\": {},\n",
        escape(env!("CARGO_PKG_VERSION"))
    ));
    s.push_str(&format!("  \"board\": {},\n", escape(&board_name())));
    s.push_str(&format!("  \"kernel\": {},\n", escape(&kernel_release())));
    s.push_str(&format!(
        "  \"config\": {{\"enabled\": {}, \"usb_offload\": {}, \"wifi_offload\": {}, \"ppe_offload\": {}, \"ethtool_offloads\": {}, \"poll_interval_ms\": {}, \"hnat_debugfs\": {}}},\n",
        json_bool(cfg.enabled),
        json_bool(cfg.usb_offload),
        json_bool(cfg.wifi_offload),
        json_bool(cfg.ppe_offload),
        json_bool(cfg.ethtool_offloads),
        cfg.poll_interval_ms,
        escape(&cfg.hnat_debugfs)
    ));
    s.push_str(&format!(
        "  \"ppe\": {{\"available\": {}, \"hnat_version\": {}, \"control\": {}, \"debugfs\": {}, \"whnat_writable\": {}, \"registered\": {}, \"external\": {}, \"offloaded_conntrack_entries\": {}}},\n",
        json_bool(hnat.available()),
        hnat.version()
            .map(|v| escape(&v))
            .unwrap_or_else(|| "null".into()),
        escape(hnat.control()),
        escape(&cfg.hnat_debugfs),
        json_bool(hnat.writable()),
        json_str_list(&reg_list),
        json_str_list(&external),
        ct.map(|v| v.to_string()).unwrap_or_else(|| "null".into())
    ));

    s.push_str("  \"usb\": [");
    for (i, d) in usb.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let feats: Vec<String> = feature_map(&d.name)
            .into_iter()
            .map(|(k, v)| format!("{}: {}", escape(&k), escape(&v)))
            .collect();
        s.push_str(&format!(
            "{{\"name\": {}, \"driver\": {}, \"speed_mbps\": {}, \"operstate\": {}, \"device_path\": {}, \"hnat_registered\": {}, \"offloads\": {{{}}}}}",
            escape(&d.name),
            d.driver.as_deref().map(escape).unwrap_or_else(|| "null".into()),
            d.speed_mbps
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into()),
            escape(&d.operstate),
            d.device_path
                .as_deref()
                .map(escape)
                .unwrap_or_else(|| "null".into()),
            json_bool(registered.contains(&d.name)),
            feats.join(", ")
        ));
    }
    s.push_str("],\n");

    s.push_str("  \"wifi\": [");
    for (i, d) in wifis.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&format!(
            "{{\"name\": {}, \"driver\": {}, \"operstate\": {}, \"hnat_registered\": {}}}",
            escape(&d.name),
            d.driver
                .as_deref()
                .map(escape)
                .unwrap_or_else(|| "null".into()),
            escape(&d.operstate),
            json_bool(registered.contains(&d.name))
        ));
    }
    s.push_str("],\n");

    s.push_str("  \"wifi_accel\": {\"modules\": {");
    for (i, m) in modules.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        let params: Vec<String> = m
            .params
            .iter()
            .map(|(k, v)| format!("{}: {}", escape(k), escape(v)))
            .collect();
        s.push_str(&format!("{}: {{{}}}", escape(&m.module), params.join(", ")));
    }
    s.push_str(&format!(
        "}}, \"debugfs_nodes\": {}}},\n",
        json_str_list(&nodes)
    ));

    s.push_str(&format!(
        "  \"offloaded_conntrack_entries\": {}\n",
        ct.map(|v| v.to_string()).unwrap_or_else(|| "null".into())
    ));
    s.push_str("}");
    println!("{s}");
}
