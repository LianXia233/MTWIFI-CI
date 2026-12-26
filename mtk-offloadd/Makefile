include $(TOPDIR)/rules.mk

PKG_NAME:=mtk-offloadd
PKG_VERSION:=0.1.0
PKG_RELEASE:=1
PKG_LICENSE:=GPL-3.0-only
PKG_MAINTAINER:=LianXia233

include $(INCLUDE_DIR)/package.mk

define Package/mtk-offloadd
  SECTION:=utils
  CATEGORY:=Utilities
  TITLE:=Rust control plane for MediaTek USB / WiFi / PPE offload
  DEPENDS:=+kmod-mediatek_hnat +ethtool
endef

define Package/mtk-offloadd/description
  Rust (std-only) control plane that discovers MediaTek MT798x netdevs,
  registers USB modem and Wi-Fi netdevs into the HNAT/PPE hardware flow
  tables through /dev/mtk_offload (Rust kernel module kmod-mtk-offload),
  falling back to the hnat/whnat_interface debugfs hook; enables the
  device-level offloads exposed by USB netdevs and reports WED/WARP/PPE
  state as text or JSON.
endef

ifeq ($(ARCH),aarch64)
  RUST_TARGET:=aarch64-unknown-linux-musl
else ifeq ($(ARCH),x86_64)
  RUST_TARGET:=x86_64-unknown-linux-musl
else ifeq ($(ARCH),arm)
  RUST_TARGET:=armv7-unknown-linux-musleabihf
else
  # 包元数据扫描（make DUMP=1）阶段 ARCH 为空，不能在这里 $(error)，
  # 否则该包会从 tmp/.packageinfo 中消失，defconfig 静默丢掉 CONFIG_PACKAGE_mtk-offloadd。
  RUST_TARGET:=
endif

CARGO_TARGET_DIR:=$(PKG_BUILD_DIR)/target
CARGO ?= cargo
RUSTC ?= rustc
RUSTDOC ?= rustdoc
CARGO_LINKER_VAR:=CARGO_TARGET_$(shell echo $(RUST_TARGET) | tr 'a-z-' 'A-Z_')_LINKER

define Build/Prepare
	mkdir -p $(PKG_BUILD_DIR)
	$(CP) ./src/Cargo.toml ./src/Cargo.lock $(PKG_BUILD_DIR)/
	$(CP) ./src/src $(PKG_BUILD_DIR)/src
endef

define Build/Compile
	@test -n "$(RUST_TARGET)" || { echo "mtk-offloadd: unsupported ARCH=$(ARCH)" >&2; exit 1; }
	cd $(PKG_BUILD_DIR) && \
		CARGO_TARGET_DIR="$(CARGO_TARGET_DIR)" \
		RUSTC="$(RUSTC)" RUSTDOC="$(RUSTDOC)" \
		$(CARGO_LINKER_VAR)="$(TARGET_CC_NOCACHE)" \
		$(CARGO) build --locked --release --target $(RUST_TARGET)
	test -x "$(CARGO_TARGET_DIR)/$(RUST_TARGET)/release/mtk-offloadd"
endef

define Package/mtk-offloadd/install
	$(INSTALL_DIR) $(1)/usr/sbin
	$(INSTALL_BIN) $(CARGO_TARGET_DIR)/$(RUST_TARGET)/release/mtk-offloadd $(1)/usr/sbin/mtk-offloadd
	$(INSTALL_DIR) $(1)/etc/init.d
	$(INSTALL_BIN) ./files/etc/init.d/mtk-offloadd $(1)/etc/init.d/mtk-offloadd
	$(INSTALL_DIR) $(1)/etc/config
	$(INSTALL_CONF) ./files/etc/config/mtk_offload $(1)/etc/config/mtk_offload
	$(INSTALL_DIR) $(1)/etc/uci-defaults
	$(INSTALL_BIN) ./files/etc/uci-defaults/99-mtk-offloadd $(1)/etc/uci-defaults/99-mtk-offloadd
	$(INSTALL_DIR) $(1)/etc/hotplug.d/net
	$(INSTALL_BIN) ./files/etc/hotplug.d/net/99-mtk-offloadd $(1)/etc/hotplug.d/net/99-mtk-offloadd
endef

$(eval $(call BuildPackage,mtk-offloadd))