# mtk-offloadd

Repository `mtk-offloadd/` is the userspace Rust control plane for the MediaTek
MT798x offload port (std-only, no crates.io dependencies, no async runtime).
Its preferred backend is the repository's Rust-for-Linux kernel module
[`kmod-mtk-offload`](../kmod-mtk-offload/README.md): `/dev/mtk_offload`.

## What it actually controls

| Layer | Kernel data path (unchanged C) | Rust control in `mtk-offloadd` |
|---|---|---|
| **PPE / HNAT** | `mtkhnat.ko` + `mtk_hnat` patches, PPE flow table | Writes `<ifname> 1/0` to `/dev/mtk_offload` (Rust kernel module `mtk_offload.ko`), which calls HNAT's exported `ppe_dev_register_hook` / `ppe_dev_unregister_hook` pointers; debugfs `hnat/whnat_interface` remains only as fallback |
| **USB acceleration** | xHCI DMA + USB netdev driver (QMI-WWAN / CDC-NCM / CDC-ETHER / RNDIS) | Detects USB netdevs from sysfs, registers them as HNAT external devices so their flows enter PPE, and enables the checksum/TSO/GSO/GRO features that `ethtool -k` exposes as changeable |
| **Wi-Fi acceleration** | `mt_wifi` / `mt_wifi7` + `warp` + `mtk_wed` WED/WARP data path | Ensures Wi-Fi netdevs are in HNAT's hook table, reports WED/WARP module params and debugfs nodes |

### Boundary (important)

There are **two Rust implementations** now:

1. **Kernel control driver** `kmod-mtk-offload` (`mtk_offload.ko`): a real
   Rust-for-Linux misc device built with `CONFIG_KERNEL_RUST=y` (OpenWrt
   `RUST_TOOLCHAIN_PREBUILT` + `BPF_TOOLCHAIN_HOST`). It owns `/dev/mtk_offload`
   and performs netdev lookup + HNAT hook registration in kernel context.
2. **Userspace control plane** `mtk-offloadd`: USB/Wi-Fi netdev discovery,
   ethtool offload configuration, status output, and hotplug reconciliation.

The **packet forwarding data path** (PPE registers, HNAT FOE tables, WED/WARP
DMA rings, separate `mt_wifi7` Wi-Fi stack) still runs in the vendor C kernel
modules. Those are closed/half-closed ABI and are not replaced by this module.
`mtk_offload.ko` is the kernel control-plane driver, not a reimplementation of
the PPE forwarding engine.

USB acceleration is likewise **not** a USB-controller-to-PPE zero-CPU path.
HNAT's ext-device path still needs the CPU to receive/inject USB packets; the
Rust layers register the USB netdev and enable device-level offloads.

## Why the debugfs patch is still kept

The kernel module uses HNAT's exported `ppe_dev_register_hook` /
`ppe_dev_unregister_hook` pointers directly, so it does **not** depend on
debugfs permissions. Chasey's `hnat_debugfs.c` still creates `whnat_interface`
with mode `0444`; the overlay keeps the `0644` change and the
`NETDEV_UNREGISTER` cleanup so older images or the fallback path remain usable
when `mtk_offload.ko` is not loaded.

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
hnat_control=chardev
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