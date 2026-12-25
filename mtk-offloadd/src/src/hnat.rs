// SPDX-License-Identifier: GPL-3.0-only
//! MediaTek HNAT/PPE debugfs control plane.
//!
//! Writing `<ifname> 1` to `hnat/whnat_interface` calls
//! `mtk_ppe_dev_register_hook(dev)`, which inserts any non-builtin netdev
//! (USB modem netdevs, Wi-Fi netdevs) into the PPE `wifi_hook_if` and `ext_if`
//! tables. Writing `<ifname> 0` calls the matching unregister hook.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Hnat {
    dir: PathBuf,
}

impl Hnat {
    pub fn new(dir: &str) -> Self {
        Self {
            dir: PathBuf::from(dir),
        }
    }

    pub fn available(&self) -> bool {
        self.dir.join("whnat_interface").exists() || self.dir.join("hnat_version").exists()
    }

    pub fn version(&self) -> Option<String> {
        read_trim(&self.dir.join("hnat_version"))
    }

    pub fn whnat_path(&self) -> PathBuf {
        self.dir.join("whnat_interface")
    }

    pub fn writable(&self) -> bool {
        fs::OpenOptions::new()
            .write(true)
            .open(self.whnat_path())
            .is_ok()
    }

    /// Debugfs nodes are created 0444 by the vendor driver. The shipped
    /// overlay patch changes the creation mode to 0644; this fallback also
    /// handles kernels patched at runtime without the source change.
    pub fn try_enable_write(&self) -> Result<(), String> {
        let path = self.whnat_path();
        if !path.exists() {
            return Err(format!("{} 不存在", path.display()));
        }
        if self.writable() {
            return Ok(());
        }
        let perms = fs::Permissions::from_mode(0o644);
        fs::set_permissions(&path, perms)
            .map_err(|e| format!("无法放开 {} 写权限: {e}", path.display()))?;
        if self.writable() {
            Ok(())
        } else {
            Err(format!(
                "{} 不可写：请确认已应用 overlay 的 whnat_interface 0644 补丁",
                path.display()
            ))
        }
    }

    pub fn registered(&self) -> BTreeSet<String> {
        fs::read_to_string(self.whnat_path())
            .map(|s| parse_registered(&s))
            .unwrap_or_default()
    }

    pub fn external(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("external_interface"))
            .map(|s| parse_external(&s))
            .unwrap_or_default()
    }

    pub fn register(&self, name: &str) -> Result<(), String> {
        self.write_cmd(name, 1)
    }

    pub fn unregister(&self, name: &str) -> Result<(), String> {
        self.write_cmd(name, 0)
    }

    fn write_cmd(&self, name: &str, enable: u8) -> Result<(), String> {
        if name.is_empty() || name.len() >= 16 {
            return Err(format!("非法接口名: {name:?}"));
        }
        let path = self.whnat_path();
        let mut file = fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .map_err(|e| format!("打开 {} 失败: {e}", path.display()))?;
        writeln!(file, "{name} {enable}").map_err(|e| format!("写 {} 失败: {e}", path.display()))
    }
}

fn read_trim(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

pub fn parse_registered(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Format: `0:rax0` (index:name). Some vendor releases print spaces.
        let name = line
            .split_once(':')
            .map(|(_, rhs)| rhs.trim())
            .unwrap_or(line);
        if !name.is_empty() {
            out.insert(name.to_string());
        }
    }
    out
}

pub fn parse_external(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        // `ext devices [0] = wwan0,  (dev=..., ifindex=7)`
        let Some((_, rhs)) = line.split_once('=') else {
            continue;
        };
        let name = rhs.split(',').next().unwrap_or("").trim();
        if !name.is_empty() {
            out.push(name.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whnat_and_external_formats() {
        let reg = parse_registered("0:rax0\n1:wwan0\n\n");
        assert!(reg.contains("rax0"));
        assert!(reg.contains("wwan0"));
        let ext = parse_external("ext devices [0] = wwan0,  (dev=0x0, ifindex=7)\n");
        assert_eq!(ext, vec!["wwan0"]);
    }

    #[test]
    fn register_writes_vendor_command_and_unlocks_readonly_node() {
        let dir = std::env::temp_dir().join(format!("mtk-offload-hnat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let node = dir.join("whnat_interface");
        fs::write(&node, "0:rax0\n").unwrap();
        fs::set_permissions(&node, fs::Permissions::from_mode(0o444)).unwrap();
        let hnat = Hnat::new(dir.to_str().unwrap());
        assert!(hnat.available());
        assert!(!hnat.writable());
        hnat.try_enable_write().unwrap();
        hnat.register("wwan0").unwrap();
        let text = fs::read_to_string(&node).unwrap();
        assert!(text.contains("wwan0 1"));
        hnat.unregister("wwan0").unwrap();
        assert!(fs::read_to_string(&node).unwrap().contains("wwan0 0"));
        let _ = fs::remove_dir_all(&dir);
    }
}
