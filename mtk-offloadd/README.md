# mtk-offloadd

`mtk-offloadd` is the Rust control plane for the MediaTek MT798x offload port in
this repository. It replaces the scattered shell/hotplug/LuCI status logic with
one small std-only Rust binary (no crates.io dependencies, no async runtime).

## What it actually controls

| Layer | Kernel data path (unchanged C) | Rust control in `mtk-offloadd` |
|---|---|---|
| **PPE / HNAT** | `mtkhnat.ko` + `mtk_hnat` patches, PPE flow table | Writes `<ifname> 1/0` to `/sys/kernel/debug/hnat/whnat_interface`, which calls `mtk_ppe_dev_register_hook()` / `mtk_ppe_dev_unregister_hook()` |
| **USB acceleration** | xHCI DMA + USB netdev driver (QMI-WWAN / CDC-NCM / CDC-ETHER / RNDIS) | Detects USB netdevs from sysfs, registers them as HNAT external devices so their flows enter PPE, and enables the checksum/TSO/GSO/GRO features that `ethtool -k` exposes as changeable |
| **Wi-Fi acceleration** | `mt_wifi` / `mt_wifi7` + `warp` + `mtk_wed` WED/WARP data path | Ensures Wi-Fi netdevs are in HNAT's hook table, reports WED/WARP module params and debugfs nodes |

### Boundary (important)

This is a **userspace control-plane rewrite in Rust**; the packet forwarding
data path (PPE registers, HNAT FOE tables, WED/WARP DMA rings) still runs in the
vendor C kernel modules. A full Rust-for-Linux rewrite of those drivers is not
part of this package: OpenWrt's 6.18 build does not enable `CONFIG_RUST`, and
the closed `mt_wifi7`/`warp` ABI is not suitable for a drop-in Rust data path.

USB acceleration is likewise **not** a USB-controller-to-PPE zero-CPU path.
HNAT's ext-device path still needs the CPU to receive/inject USB packets; the
Rust layer registers the USB netdev and enables device-level offloads.

## Why the debugfs patch is needed

Chasey's `hnat_debugfs.c` creates `whnat_interface` with mode `0444` even though
it already implements `.write = hnat_whnat_write`. `Scripts/overlay-mtk.sh`
changes that creation mode to `0644` so the root daemon can use the existing
vendor registration hook. No new kernel ABI is invented.

## CLI

```sh
mtk-offloadd daemon          # procd service loop
mtk-offloadd apply           # reconcile once (used by net hotplug and manually)
mtk-offloadd status          # text status
mtk-offloadd status --json   # machine-readable status
mtk-offloadd cleanup         # unregister USB netdevs from HNAT
```

Example status:

```text
ppe_available=1
hnat_version=V5
hnat_whnat_writable=1
hnat_registered=rax0,wwan0
usb_netdev=wwan0 driver=qmi_wwan speed_mbps=1000 operstate=up hnat=1 offloads=rx-checksumming=on,tx-checksumming=on,...
wifi_netdev=rax0 driver=mt_wifi7 operstate=up hnat=1
```

## Configuration

`/etc/config/mtk_offload` (UCI subset parsed directly by the daemon):

| Option | Default | Meaning |
|---|---|---|
| `enabled` | `1` | Master switch |
| `usb_offload` | `1` | Handle USB netdevs |
| `ethtool_offloads` | `1` | Enable changeable ethtool offloads on USB netdevs |
| `wifi_offload` | `1` | Ensure Wi-Fi netdevs are registered in HNAT |
| `ppe_offload` | `1` | Register eligible netdevs through `whnat_interface` |
| `poll_interval_ms` | `1500` | Reconciliation interval (200..60000) |
| `hnat_debugfs` | `/sys/kernel/debug/hnat` | HNAT debugfs directory |
| `list usb_prefix` | `usb`, `wwan`, `rndis` | Name prefixes treated as USB when sysfs path is inconclusive |
| `list wifi_prefix` | `ra`, `rax`, `wlan` | Name prefixes treated as Wi-Fi |

## Tests

```sh
cd mtk-offloadd/src
cargo test
cargo build --release
```

The crate has no dependencies outside `std`, so `cargo build --locked` works
offline and cross-compiles with the same `aarch64-unknown-linux-musl` sysroot
used by the other Rust packages in this repository.