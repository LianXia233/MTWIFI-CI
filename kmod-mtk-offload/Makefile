# SPDX-License-Identifier: GPL-2.0-only
#
# kmod-mtk-offload — Rust 内核控制驱动（Linux 6.18 Rust-for-Linux）
#
# 通过导出的 HNAT 函数指针 ppe_dev_register_hook / ppe_dev_unregister_hook
# 把 USB 蜂窝网卡和 Wi-Fi netdev 注册到 MT798x PPE 外部设备表。
# 这是真正的内核模块（.ko），不是用户态程序；PPE 流表/硬件转发数据面
# 仍由 mtkhnat.ko 执行。

include $(TOPDIR)/rules.mk
include $(INCLUDE_DIR)/kernel.mk

PKG_NAME:=kmod-mtk-offload
PKG_VERSION:=0.1.0
PKG_RELEASE:=1
PKG_LICENSE:=GPL-2.0-only
PKG_MAINTAINER:=LianXia233
PKG_BUILD_DEPENDS:=kmod-mediatek_hnat

include $(INCLUDE_DIR)/package.mk

define KernelPackage/mtk-offload
  SUBMENU:=Network Support
  TITLE:=Rust PPE offload control driver for MT798x USB / Wi-Fi
  DEPENDS:=@TARGET_mediatek +kmod-mediatek_hnat
  FILES:=$(PKG_BUILD_DIR)/mtk_offload.ko
  AUTOLOAD:=$(call AutoProbe,mtk_offload)
endef

define KernelPackage/mtk-offload/description
  Rust-for-Linux kernel module exposing /dev/mtk_offload. Writing
  "<ifname> 1" or "<ifname> 0" registers or unregisters a USB or Wi-Fi
  netdev through the MediaTek HNAT/PPE exported hooks. It is the in-kernel
  replacement for the vendor hnat/whnat_interface debugfs write path.
endef

define Build/Prepare
	mkdir -p $(PKG_BUILD_DIR)
	$(CP) ./src/Makefile ./src/mtk_offload_main.rs ./src/mtk_offload_shim.c $(PKG_BUILD_DIR)/
endef

define Build/Compile
	$(KERNEL_MAKE) M="$(PKG_BUILD_DIR)" modules
endef

$(eval $(call KernelPackage,mtk-offload))