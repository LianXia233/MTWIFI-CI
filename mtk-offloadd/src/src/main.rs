// SPDX-License-Identifier: GPL-3.0-only
//! mtk-offloadd — Rust control plane for MediaTek MT798x USB / Wi-Fi / PPE
//! hardware acceleration.
//!
//! This binary is the userspace half of the offload port. The packet data
//! path (PPE/HNAT tables, WED/WARP DMA rings) remains in the kernel; this
//! daemon owns discovery, ext-device registration, device-level USB offloads
//! and observability so the policy is no longer scattered across hotplug,
//! LuCI and vendor shell scripts.

mod config;
mod ethtool;
mod hnat;
mod netdev;
mod status;
mod wifi;

use config::Config;
use hnat::Hnat;
use netdev::Kind;
use std::collections::HashSet;
use std::thread;
use std::time::Duration;

const CONFIG_PATH: &str = "/etc/config/mtk_offload";

#[derive(Default)]
struct Report {
    registered: Vec<String>,
    ethtool: Vec<(String, Vec<String>)>,
    errors: Vec<String>,
}

struct Engine {
    /// Netdevs for which we already attempted ethtool device-offload setup.
    applied: HashSet<String>,
    /// Netdevs this process registered into HNAT (never unregister foreign ones).
    registered_by_us: HashSet<String>,
    /// Errors already printed, to keep the polling daemon quiet.
    seen_errors: HashSet<String>,
}

impl Engine {
    fn new() -> Self {
        Self {
            applied: HashSet::new(),
            registered_by_us: HashSet::new(),
            seen_errors: HashSet::new(),
        }
    }

    fn note_error(&mut self, key: String, msg: String, verbose: bool, report: &mut Report) {
        if verbose || self.seen_errors.insert(key) {
            eprintln!("[mtk-offloadd] ERROR: {msg}");
        }
        report.errors.push(msg);
    }

    /// Unregister every netdev this process registered. Registrations made
    /// by the driver itself are never in `registered_by_us`, so they survive.
    fn release_owned(&mut self, hnat: &Hnat, why: &str) {
        for name in self.registered_by_us.clone() {
            let _ = hnat.unregister(&name);
            self.registered_by_us.remove(&name);
            println!("[mtk-offloadd] PPE unregistered ({why}): {name}");
        }
    }

    fn reconcile(&mut self, cfg: &Config, verbose: bool) -> Report {
        let mut report = Report::default();
        if !cfg.enabled {
            // Master switch off: stop reconciling, but hand back the PPE
            // registrations we own instead of leaving them active.
            let hnat = Hnat::new(&cfg.hnat_debugfs);
            self.release_owned(&hnat, "disabled");
            return report;
        }
        let hnat = Hnat::new(&cfg.hnat_debugfs);
        let ppe_ready = cfg.ppe_offload && hnat.available();
        if ppe_ready {
            if let Err(e) = hnat.try_enable_write() {
                self.note_error("hnat:write".into(), e, verbose, &mut report);
            }
        }

        let devs = netdev::discover();
        let mut current: HashSet<String> = HashSet::new();
        let mut registered = hnat.registered();

        for d in &devs {
            current.insert(d.name.clone());
            let eligible = match d.kind {
                Kind::Usb => cfg.usb_offload,
                Kind::Wifi => cfg.wifi_offload,
                _ => false,
            };

            if ppe_ready && eligible {
                // The Rust kernel chardev does not provide a readable table; keep
                // our own registration set so we do not re-register every tick.
                if !registered.contains(&d.name) && !self.registered_by_us.contains(&d.name) {
                    match hnat.register(&d.name) {
                        Ok(()) => {
                            registered.insert(d.name.clone());
                            self.registered_by_us.insert(d.name.clone());
                            report.registered.push(d.name.clone());
                            println!("[mtk-offloadd] PPE registered: {}", d.name);
                        }
                        Err(e) => self.note_error(
                            format!("ppe:{}", d.name),
                            format!("PPE 注册 {} 失败: {e}", d.name),
                            verbose,
                            &mut report,
                        ),
                    }
                }
            } else if self.registered_by_us.contains(&d.name) {
                let _ = hnat.unregister(&d.name);
                self.registered_by_us.remove(&d.name);
                println!("[mtk-offloadd] PPE unregistered: {}", d.name);
            }

            if d.kind == Kind::Usb
                && cfg.usb_offload
                && cfg.ethtool_offloads
                && !self.applied.contains(&d.name)
            {
                match ethtool::apply(&d.name) {
                    Ok(changed) => {
                        self.applied.insert(d.name.clone());
                        if !changed.is_empty() {
                            println!(
                                "[mtk-offloadd] USB offload enabled on {}: {}",
                                d.name,
                                changed.join(",")
                            );
                            report.ethtool.push((d.name.clone(), changed));
                        }
                    }
                    Err(e) => {
                        self.applied.insert(d.name.clone());
                        self.note_error(
                            format!("ethtool:{}", d.name),
                            format!("USB offload 配置 {} 失败: {e}", d.name),
                            verbose,
                            &mut report,
                        );
                    }
                }
            }
        }

        // Hot-unplug or disabled policy: release registrations we own.
        let gone: Vec<String> = self
            .registered_by_us
            .iter()
            .filter(|n| !current.contains(*n))
            .cloned()
            .collect();
        for name in &gone {
            let _ = hnat.unregister(name);
            self.registered_by_us.remove(name);
            println!("[mtk-offloadd] PPE unregistered (gone): {name}");
        }
        self.applied.retain(|n| current.contains(n));
        // Forget errors for interfaces that disappeared so re-plug logs again.
        for name in &gone {
            self.seen_errors.retain(|k| !k.ends_with(name));
        }
        report
    }
}

fn daemon() {
    println!("[mtk-offloadd] daemon starting (config {CONFIG_PATH})");
    let mut engine = Engine::new();
    loop {
        let cfg = Config::load(CONFIG_PATH);
        let _ = engine.reconcile(&cfg, false);
        thread::sleep(Duration::from_millis(cfg.poll_interval_ms));
    }
}

fn cmd_apply() -> i32 {
    let cfg = Config::load(CONFIG_PATH);
    let mut engine = Engine::new();
    let report = engine.reconcile(&cfg, true);
    for (iface, feats) in &report.ethtool {
        println!("ethtool {iface}: {}", feats.join(","));
    }
    for iface in &report.registered {
        println!("hnat register: {iface}");
    }
    if report.errors.is_empty() {
        0
    } else {
        1
    }
}

fn cmd_cleanup() -> i32 {
    let cfg = Config::load(CONFIG_PATH);
    let hnat = Hnat::new(&cfg.hnat_debugfs);
    let registered = hnat.registered();
    let mut rc = 0;
    for d in netdev::discover() {
        if d.kind == Kind::Usb && registered.contains(&d.name) {
            match hnat.unregister(&d.name) {
                Ok(()) => println!("hnat unregister: {}", d.name),
                Err(e) => {
                    eprintln!("[mtk-offloadd] unregister {} failed: {e}", d.name);
                    rc = 1;
                }
            }
        }
    }
    rc
}

fn usage() {
    println!(
        "mtk-offloadd {} — MediaTek USB/WiFi/PPE offload control plane\n\
         \n\
         Usage:\n\
           mtk-offloadd daemon     Run the reconciliation loop (procd)\n\
           mtk-offloadd apply      Apply policy once and print changes\n\
           mtk-offloadd status     Print PPE/USB/WiFi status\n\
           mtk-offloadd status --json  Machine-readable status\n\
           mtk-offloadd cleanup    Unregister USB netdevs from HNAT\n\
           mtk-offloadd version    Print version",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("daemon");
    let rc = match cmd {
        "daemon" | "run" => {
            daemon();
            0
        }
        "apply" => cmd_apply(),
        "status" => {
            let cfg = Config::load(CONFIG_PATH);
            if args.iter().any(|a| a == "--json" || a == "-j") {
                status::print_json(&cfg);
            } else {
                status::print_text(&cfg);
            }
            0
        }
        "cleanup" => cmd_cleanup(),
        "version" | "--version" | "-V" => {
            println!("mtk-offloadd {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "help" | "--help" | "-h" => {
            usage();
            0
        }
        other => {
            eprintln!("mtk-offloadd: unknown command '{other}'");
            usage();
            2
        }
    };
    std::process::exit(rc);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_releases_only_daemon_owned_registrations() {
        let dir = std::env::temp_dir().join(format!("mtk-offload-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // `rax0` stands in for a registration the Wi-Fi driver made itself.
        let node = dir.join("whnat_interface");
        std::fs::write(&node, "0:rax0\n").unwrap();

        let mut engine = Engine::new();
        engine.registered_by_us.insert("wwan0".into());
        let cfg = Config {
            enabled: false,
            hnat_debugfs: dir.to_str().unwrap().into(),
            ..Config::default()
        };

        let report = engine.reconcile(&cfg, true);
        assert!(report.errors.is_empty());
        assert!(engine.registered_by_us.is_empty());
        assert_eq!(std::fs::read_to_string(&node).unwrap(), "wwan0 0\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
