# CHANGELOG

## [Unreleased]

### Added

- 新增 `mtk-offloadd`：纯 Rust（std-only）的 USB / Wi-Fi / PPE 硬件加速控制面，负责 sysfs 网卡识别、`hnat/whnat_interface` 注册 USB 蜂窝网卡与 Wi-Fi netdev、USB ethtool offload 配置、WED/WARP 状态汇总及文本/JSON 输出。
- 新增配套 OpenWrt 包（`mtk-offloadd`）与 procd init、net hotplug、UCI 配置；overlay 放开 `hnat_debugfs.c` 的 `whnat_interface` 创建权限到 0644，使现有 `mtk_ppe_dev_register_hook()` 可由 Rust 控制面调用。
- 新增 `mtk-offloadd status --json` 与 `apply` / `cleanup` 子命令，替换分散在 shell 里的只读状态脚本。
- 新增 `kmod-mtk-offload`：Rust-for-Linux 内核控制驱动 `mtk_offload.ko`，提供 `/dev/mtk_offload`（`<ifname> 1|0`），在内核态调用 `mtkhnat.ko` 导出的 `ppe_dev_register_hook` / `ppe_dev_unregister_hook` 完成 USB/Wi-Fi netdev 的 PPE 注册/注销。
- `mtk-offloadd` 优先使用 `/dev/mtk_offload`，无该模块时回退 debugfs；状态输出新增 `hnat_control=chardev|debugfs`。
- `Config/common.txt` 启用 `CONFIG_RUST_TOOLCHAIN_PREBUILT=y`、`CONFIG_BPF_TOOLCHAIN_HOST=y`、`CONFIG_TARGET_OPTIONS=y`、`CONFIG_KERNEL_RUST=y` 与 `CONFIG_PACKAGE_kmod-mtk-offload=y`。
- `verify-port.sh` / `verify-artifacts.sh` 增加内核 Rust 配置、kmod 包、`mtk_offload.ko` 与 `CONFIG_RUST=y` 断言。
- 新增独立的 `mainline/` 构建路线，固定 ImmortalWrt `73bc086a62f951d96e5d7404f04c4d73e141cad2` 与 mt76 `0936617dc529ff9da0385221d3fa6de732231177`。
- 新增 H5000M MT7992 variant 23 固件配置，以及 AP3000M MT7976 DBDC/MT7981 WO 固件配置。
- 新增自写 `mt7996` TX-only WED 补丁：保留 TX WED/AMSDU，无 WO 时恢复 CPU RX reorder，并修正 RRO 启动、复位恢复和 RX 统计分支。
- 新增模块参数与防火墙硬件流表默认配置：`mt7996e wed_enable=1 wed_rro=0`，`mt7915e wed_enable=1`。
- 新增 `mtwifi-offload-status`，输出 WED、PPE、conntrack、flowtable 与 USB netdev checksum/TSO/GSO/GRO 状态。
- 新增跨 Windows/WSL 与 Linux 的构建入口和静态校验脚本。
- 新增独立的 `mainline-mt76.yml`，支持手动编译 H5000M、AP3000M 或全部设备，并校验模块、固件、模块参数和 profile 约束。
- 两台 profile 补齐主线 RTL8152、CDC-NCM/CDC-Ether 与 QMI-WWAN 驱动。
- 新增 USB netdev 热插拔脚本，只开启 `ethtool -k` 实际暴露的 checksum、TSO、GSO、GRO/LRO 特性。
- USB 状态报告增加驱动名、协商速率与设备级 offload 标记。
- 两台 profile 显式关闭无关的 `bridger`，避免连带构建 LLVM/BPF 工具链。

### Verification

- [x] 全部新增文件保持 LF。
- [x] profile、包内容、模块参数、补丁文本与 shell/JavaScript 语法检查通过。
- [x] 自写补丁已对固定 mt76 源文件执行真实 `git apply --check`。
- [x] `mtk_offload_main.rs` 已用 Rust 1.99.1 + Linux 6.18 头文件/Rust 库本地编译通过（`RUSTC [M]` 成功，`mtk_offload.o` 链接成功；无完整 vmlinux 的 modpost 未闭合属本地验证限制）。
- [x] H5000M 重新生成 defconfig 后，`bridger`、`NEED_BPF_TOOLCHAIN`、`USE_LLVM_BUILD` 均未选中。
- [x] H5000M 与 AP3000M defconfig 均已选中 RTL8152、CDC-NCM/CDC-Ether 与 QMI-WWAN 驱动。
- [x] H5000M mt76 模块真实编译完成。
- [x] H5000M RTL8152、CDC-NCM/CDC-Ether、QMI-WWAN 模块与 `mtwifi-mainline` APK 真实编译完成。
- [ ] `mainline-mt76.yml` 手动触发并完成真实构建。
- [ ] H5000M 与 AP3000M 完整镜像构建及产物检查完成。
- [ ] AP3000M 真实 defconfig 与完整 WED/WO RRO 实机计数器验证完成。
- [ ] H5000M TX WED/PPE 与 USB 设备级 offload 实机验证完成。

### Boundaries

- `mainline/` 是固定版本主线 GPL mt76 驱动加自写集成补丁，不是从零逐行重写驱动。
- 该路线使用独立 CI workflow，不修改现有闭源驱动 workflow。
- MT7987 没有可验证的 WO 固件与设备树资源，H5000M WiFi RX 不宣称硬件卸载。
- 当前主线 PPE 不支持普通 USB netdev 绕过 CPU 的硬件 NAT；USB 侧只验证设备自身 offload 能力与软件流表。
- 厂商 HNAT ext-device 路径仍需要 CPU 接收/注入 USB 报文，不等于 USB 控制器直连 PPE，本次未将其包装成零 CPU 旁路。
- `kmod-mtk-offload` 是 Rust 内核控制驱动，不替换 `mtkhnat.ko` 的 PPE 流表/转发数据面，也不重写闭源 `mt_wifi7` / `warp` / `mtk_wed`。
