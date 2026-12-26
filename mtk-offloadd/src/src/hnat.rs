// SPDX-License-Identifier: GPL-3.0-only
//! MediaTek HNAT/PPE control plane.
//!
//! Preferred path: the Rust-for-Linux kernel module `mtk_offload` exposes
//! `/dev/mtk_offload`; writing `<ifname> 1` or `<ifname> 0` calls the exported
//! `ppe_dev_register_hook` / `ppe_dev_unregister_hook` pointers inside the
//! kernel. If the module is not loaded, fall back to the vendor
//! `hnat/whnat_interface` debugfs node (which calls the same HNAT functions).

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const DEFAULT_CHARDEV: &str = "/dev/mtk_offload";

#[derive(Clone, Debug)]
pub struct Hnat {
    dir: PathBuf,
    chardev: Option<PathBuf>,
}

impl Hnat {
    pub fn new(dir: &str) -> Self {
        Self::with_chardev(dir, Some(PathBuf::from(DEFAULT_CHARDEV)))
    }

    /// Construct with an explicit chardev path; `None` forces debugfs (tests).
    pub fn with_chardev(dir: &str, chardev: Option<PathBuf>) -> Self {
        Self {
            dir: PathBuf::from(dir),
            chardev,
        }
    }

    fn active_chardev(&self) -> Option<&Path> {
        self.chardev.as_deref().filter(|p| p.exists())
    }

    pub fn control(&self) -> &'static str {
        if self.active_chardev().is_some() {
            "chardev"
        } else {
            "debugfs"
        }
    }

    pub fn available(&self) -> bool {
        self.active_chardev().is_some()
            || self.dir.join("whnat_interface").exists()
            || self.dir.join("hnat_version").exists()
    }

    pub fn version(&self) -> Option<String> {
        read_trim(&self.dir.join("hnat_version"))
    }

    pub fn whnat_path(&self) -> PathBuf {
        self.dir.join("whnat_interface")
    }

    pub fn writable(&self) -> bool {
        if let Some(dev) = self.active_chardev() {
            return fs::OpenOptions::new().write(true).open(dev).is_ok();
        }
        fs::OpenOptions::new()
            .write(true)
            .open(self.whnat_path())
            .is_ok()
    }

    /// Debugfs nodes are created 0444 by the vendor driver. The shipped
    /// overlay patch changes the creation mode to 0644; this fallback also
    /// handles kernels patched at runtime without the source change.
    pub fn try_enable_write(&self) -> Result<(), String> {
        if let Some(dev) = self.active_chardev() {
            if self.writable() {
                return Ok(());
            }
            return Err(format!(
                "{} 不可写：请检查 mtk_offload 内核模块权限",
                dev.display()
            ));
        }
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
        let path = match self.active_chardev() {
            Some(dev) => dev.to_path_buf(),
            None => self.whnat_path(),
        };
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
        let hnat = Hnat::with_chardev(dir.to_str().unwrap(), None);
        assert_eq!(hnat.control(), "debugfs");
        assert!(hnat.available());
        // Assert on the mode bits: root (CAP_DAC_OVERRIDE) can open a 0444
        // node for writing, so `writable()` is only meaningful for plain users.
        assert_eq!(fs::metadata(&node).unwrap().permissions().mode() & 0o222, 0);
        hnat.try_enable_write().unwrap();
        hnat.register("wwan0").unwrap();
        let text = fs::read_to_string(&node).unwrap();
        assert!(text.contains("wwan0 1"));
        hnat.unregister("wwan0").unwrap();
        assert!(fs::read_to_string(&node).unwrap().contains("wwan0 0"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prefers_rust_kernel_chardev_and_writes_command_there() {
        let dir = std::env::temp_dir().join(format!("mtk-offload-chr-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let deck = dir.join("whnat_interface");
        fs::write(&deck, "0:rax0\n").unwrap();
        let chr = dir.join("mtk_offload");
        fs::write(&chr, "").unwrap();
        let hnat = Hnat::with_chardev(dir.to_str().unwrap(), Some(chr.clone()));
        assert_eq!(hnat.control(), "chardev");
        assert!(hnat.available());
        assert!(hnat.writable());
        hnat.register("wwan0").unwrap();
        assert_eq!(fs::read_to_string(&chr).unwrap(), "wwan0 1\n");
        assert_eq!(fs::read_to_string(&deck).unwrap(), "0:rax0\n");
        hnat.unregister("wwan0").unwrap();
        assert_eq!(fs::read_to_string(&chr).unwrap(), "wwan0 0\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
