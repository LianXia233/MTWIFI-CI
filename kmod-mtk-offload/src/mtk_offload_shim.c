// SPDX-License-Identifier: GPL-2.0-only
/*
 * Minimal C shim for kernel inline helpers that Rust cannot call directly.
 * dev_put() is a static inline in include/linux/netdevice.h in Linux 6.18
 * (it drops the netdev refcount and feeds the tracker), so keep the single
 * inline call here and let the Rust module own the device logic.
 */
#include <linux/netdevice.h>

void mtk_offload_dev_put(struct net_device *dev);

void mtk_offload_dev_put(struct net_device *dev)
{
	dev_put(dev);
}