#!/bin/bash
# SPDX-License-Identifier: MIT
# Copyright (C) 2026 LianXia233
#
# host-setup.sh —— 编译宿主准备（root 执行）：系统精简、依赖安装、时区

set -euo pipefail

export DEBIAN_FRONTEND=noninteractive

# GitHub runner 容器没有 systemd；full-upgrade 升级到 php-fpm 等包时
# postinst 的 invoke-rc.d restart 会因 dbus 不可用直接让 dpkg 失败。
# policy-rc.d 返回 101 告诉维护脚本不要启动/重启服务。
if [ ! -x /usr/sbin/policy-rc.d ]; then
	cat > /usr/sbin/policy-rc.d <<'EOF'
#!/bin/sh
exit 101
EOF
	chmod +x /usr/sbin/policy-rc.d
fi

apt-get -yqq purge firefox >/dev/null 2>&1 || true
apt-get -yqq update
apt-get -yqq full-upgrade
apt-get -yqq autoremove --purge
apt-get -yqq autoclean
apt-get -yqq clean

apt-get install -y --no-install-recommends \
	bc bison build-essential bzip2 ca-certificates ccache clang \
	cmake cpio curl device-tree-compiler dos2unix file flex \
	g++-multilib gawk gcc-multilib genisoimage gettext git jq \
	libbpf-dev libclang-dev libdw-dev libelf-dev libncurses-dev libssl-dev lld \
	llvm ninja-build patch perl pkgconf python3 python3-cryptography \
	python3-dev python3-packaging python3-pyelftools python3-setuptools \
	qemu-utils rsync swig unzip wget xz-utils zlib1g-dev zstd

# Ubuntu 的 llvm 包有时只装版本化 llvm-config-NN；Rust 内核 bindgen 的
# RUST_LIBCLANG_PATH 通过 llvm-config --libdir 定位 libclang，补一个通用名。
if ! command -v llvm-config >/dev/null 2>&1; then
	LLVM_CONFIG=$(ls -1 /usr/bin/llvm-config-* 2>/dev/null | sort -V | tail -n1 || true)
	if [ -n "$LLVM_CONFIG" ]; then
		ln -sf "$LLVM_CONFIG" /usr/local/bin/llvm-config
	fi
fi

# rustup（runner 自带，缺了补上；Rust 插件引导用）
if ! command -v rustup >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/rustup" ]; then
	curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --profile minimal
fi

timedatectl set-timezone "Asia/Shanghai" 2>/dev/null || true

# 编译目录放系统盘根，规避 runner 主盘 14G 空间瓶颈
mkdir -p /mnt/build_wrt
chown "${USER:-runner}:${USER:-runner}" /mnt/build_wrt
echo "[host] 编译宿主就绪：$(nproc) 核 / $(df -h /mnt | awk 'NR==2{print $4}') 可用于 /mnt"
