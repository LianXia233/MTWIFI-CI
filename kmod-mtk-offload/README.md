# kmod-mtk-offload

Rust-for-Linux kernel control driver for MediaTek MT798x PPE/HNAT offload
(MT7987A / H5000M and MT7981B / AP3000M).

## What it is

- Compiles to `mtk_offload.ko` with Linux 6.18 `CONFIG_RUST=y`.
- Registers misc device `/dev/mtk_offload`.
- Write protocol (same syntax as the vendor debugfs node):

```text
echo "wwan0 1" > /dev/mtk_offload   # register a USB/Wi-Fi netdev into HNAT/PPE
echo "wwan0 0" > /dev/mtk_offload   # unregister it
```

- `mtk_offload_main.rs` looks up the netdev with exported `dev_get_by_name()`
  and calls the function pointers exported by `mtkhnat.ko`:
  `ppe_dev_register_hook` / `ppe_dev_unregister_hook`. If the pointers are
  NULL (HNAT not enabled yet), the write returns `-ENXIO`.
- Read returns the last operation result, e.g. `ok registered`.

## Files

| File | Purpose |
|---|---|
| `src/mtk_offload_main.rs` | Rust kernel module: misc device, parser, hook calls |
| `src/mtk_offload_shim.c` | tiny C shim for the `static inline dev_put()` helper |
| `src/Makefile` | out-of-tree Kbuild composite module `mtk_offload.ko` |
| `Makefile` | OpenWrt `KernelPackage` definition, `PKG_BUILD_DEPENDS:=kmod-mediatek_hnat` |

## Build requirements

- `CONFIG_KERNEL_RUST=y` with OpenWrt `RUST_TOOLCHAIN_PREBUILT` (Rust 1.99.1 +
  `rust-src`) and `BPF_TOOLCHAIN_HOST` (host `libclang` + `bindgen`).
- Kernel architecture aarch64 uses the built-in `aarch64-unknown-none` Rust
  target; no custom JSON target is generated for ARM64.

## Boundary

This is a **kernel control driver**, not a new packet-forwarding engine. The
PPE flow table, HNAT FOE, WED/WARP DMA data path, and closed `mt_wifi` /
`mt_wifi7` Wi-Fi stack remain in the vendor C modules. USB netdevs still need
CPU receive/inject; this module only replaces the debugfs write path with a
Rust kernel ABI and in-kernel netdev lookup.
