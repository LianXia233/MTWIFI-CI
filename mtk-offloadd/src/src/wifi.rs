// SPDX-License-Identifier: GPL-3.0-only
//! Wi-Fi / WED / WARP acceleration observability.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleParams {
    pub module: String,
    pub params: BTreeMap<String, String>,
}

pub const ACCEL_MODULES: &[&str] = &[
    "mt_wed", "mtk_wed", "warp", "mtk_warp", "mt_hwifi", "mt7996e", "mt7915e",
];

pub fn read_modules() -> Vec<ModuleParams> {
    read_modules_in(Path::new("/sys/module"))
}

pub fn read_modules_in(root: &Path) -> Vec<ModuleParams> {
    let mut out = Vec::new();
    for module in ACCEL_MODULES {
        let dir = root.join(module).join("parameters");
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut params = BTreeMap::new();
        for entry in entries.flatten() {
            let key = entry.file_name().to_string_lossy().to_string();
            if let Ok(raw) = fs::read_to_string(entry.path()) {
                params.insert(key, raw.trim().chars().take(256).collect());
            }
        }
        if !params.is_empty() {
            out.push(ModuleParams {
                module: (*module).to_string(),
                params,
            });
        }
    }
    out
}

/// List one level of debugfs entries that look like WED/WARP/PPE counters.
pub fn accel_debugfs_nodes() -> Vec<String> {
    let root = Path::new("/sys/kernel/debug");
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_ascii_lowercase();
        if lower.contains("wed") || lower.contains("warp") || lower.starts_with("ppe") {
            out.push(entry.path().to_string_lossy().to_string());
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_module_parameters() {
        let tmp = std::env::temp_dir().join(format!("mtk-offload-wifi-{}", std::process::id()));
        let p = tmp.join("mtk_wed/parameters");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("wed_enable"), "1\n").unwrap();
        let mods = read_modules_in(&tmp);
        assert_eq!(mods.len(), 1);
        assert_eq!(
            mods[0].params.get("wed_enable").map(String::as_str),
            Some("1")
        );
        let _ = fs::remove_dir_all(&tmp);
    }
}
