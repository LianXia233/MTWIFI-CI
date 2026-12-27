// SPDX-License-Identifier: GPL-2.0-only
//! Rust-for-Linux PPE offload control driver for MediaTek MT798x.
//!
//! Exposes `/dev/mtk_offload` (misc device). Userspace writes one command:
//!
//! ```text
//! <ifname> 1    register netdev into HNAT/PPE wifi_hook_if + ext_if
//! <ifname> 0    unregister netdev from HNAT/PPE
//! ```
//!
//! The module calls the function pointers exported by `mtkhnat.ko`:
//! `ppe_dev_register_hook` / `ppe_dev_unregister_hook`. Those pointers are
//! populated by the vendor HNAT driver once `hnat_enable_hook()` runs; when
//! HNAT is not ready the write returns `-ENXIO`.
//!
//! The packet data path (PPE flow table, NHAT/WED/WARP DMA) remains in the
//! vendor C modules, as the closed Wi-Fi stack is not a Rust-replaceable ABI.
//! This module replaces the userspace-writable debugfs control path with a
//! real kernel driver.

use core::pin::Pin;

use kernel::{
    c_str,
    device::Device,
    fs::{File, Kiocb},
    iov::{IovIterDest, IovIterSource},
    miscdevice::{MiscDevice, MiscDeviceOptions, MiscDeviceRegistration},
    new_mutex,
    prelude::*,
    sync::{aref::ARef, Mutex},
};

module! {
    type: MtkOffloadModule,
    name: "mtk_offload",
    authors: ["LianXia233"],
    description: "Rust PPE offload control driver for MT798x USB/Wi-Fi netdevs",
    license: "GPL",
}

/* Opaque kernel objects: we never dereference them in Rust. */
#[repr(C)]
struct Net {
    _private: [u8; 1],
}

#[repr(C)]
struct NetDevice {
    _private: [u8; 1],
}

unsafe extern "C" {
    static init_net: Net;
    /* Exported by mtkhnat.ko (EXPORT_SYMBOL in hnat.c). */
    static ppe_dev_register_hook: Option<unsafe extern "C" fn(*mut NetDevice)>;
    static ppe_dev_unregister_hook: Option<unsafe extern "C" fn(*mut NetDevice)>;
    /* Exported by net/core/dev.c. */
    fn dev_get_by_name(net: *mut Net, name: *const c_char) -> *mut NetDevice;
    /* mtk_offload_shim.c: wraps the static inline dev_put(). */
    fn mtk_offload_dev_put(dev: *mut NetDevice);
}

#[pin_data]
struct MtkOffloadModule {
    #[pin]
    miscdev: MiscDeviceRegistration<MtkOffloadDevice>,
}

impl kernel::InPlaceModule for MtkOffloadModule {
    fn init(_module: &'static ThisModule) -> impl PinInit<Self, Error> {
        pr_info!("mtk_offload: Rust PPE offload control driver loaded\n");

        let options = MiscDeviceOptions {
            name: c_str!("mtk_offload"),
        };

        try_pin_init!(Self {
            miscdev <- MiscDeviceRegistration::register(options),
        })
    }
}

struct Inner {
    /* Last operation result returned by read(). */
    buffer: KVVec<u8>,
}

#[pin_data(PinnedDrop)]
struct MtkOffloadDevice {
    #[pin]
    inner: Mutex<Inner>,
    dev: ARef<Device>,
}

#[vtable]
impl MiscDevice for MtkOffloadDevice {
    type Ptr = Pin<KBox<Self>>;

    fn open(_file: &File, misc: &MiscDeviceRegistration<Self>) -> Result<Pin<KBox<Self>>> {
        let dev = ARef::from(misc.device());
        pr_info!("mtk_offload: /dev/mtk_offload opened\n");

        KBox::try_pin_init(
            try_pin_init! {
                MtkOffloadDevice {
                    inner <- new_mutex!(Inner {
                        buffer: KVVec::new(),
                    }),
                    dev: dev,
                }
            },
            GFP_KERNEL,
        )
    }

    fn read_iter(mut kiocb: Kiocb<'_, Self::Ptr>, iov: &mut IovIterDest<'_>) -> Result<usize> {
        let me = kiocb.file();
        let inner = me.inner.lock();
        iov.simple_read_from_buffer(kiocb.ki_pos_mut(), &inner.buffer)
    }

    fn write_iter(mut kiocb: Kiocb<'_, Self::Ptr>, iov: &mut IovIterSource<'_>) -> Result<usize> {
        let me = kiocb.file();

        let mut req = KVVec::new();
        let len = iov.copy_from_iter_vec(&mut req, GFP_KERNEL)?;
        if len == 0 || len > 64 {
            return Err(EINVAL);
        }

        let outcome = apply_command(req.as_slice());
        *kiocb.ki_pos_mut() = 0;

        let mut inner = me.inner.lock();
        inner.buffer.clear();
        inner
            .buffer
            .extend_from_slice(outcome.message.as_bytes(), GFP_KERNEL)
            .map_err(|_| ENOMEM)?;
        drop(inner);

        match outcome.result {
            Ok(()) => Ok(len),
            Err(err) => Err(err),
        }
    }
}

struct Outcome {
    result: Result<()>,
    message: &'static str,
}

/// Parse `<ifname> <1|0>` and call the HNAT exported hook pointer.
fn apply_command(req: &[u8]) -> Outcome {
    let text = match core::str::from_utf8(req) {
        Ok(text) => text,
        Err(_) => {
            return Outcome {
                result: Err(EINVAL),
                message: "err invalid utf8\n",
            }
        }
    };

    let mut parts = text.split_ascii_whitespace();
    let Some(name) = parts.next() else {
        return Outcome {
            result: Err(EINVAL),
            message: "err missing interface\n",
        };
    };
    let Some(op) = parts.next() else {
        return Outcome {
            result: Err(EINVAL),
            message: "err missing 1|0\n",
        };
    };
    if parts.next().is_some() {
        return Outcome {
            result: Err(EINVAL),
            message: "err trailing tokens\n",
        };
    }

    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() >= 16 || bytes.contains(&0) {
        return Outcome {
            result: Err(EINVAL),
            message: "err bad interface name\n",
        };
    }

    let enable = match op {
        "1" | "on" | "register" => true,
        "0" | "off" | "unregister" => false,
        _ => {
            return Outcome {
                result: Err(EINVAL),
                message: "err bad operation\n",
            }
        }
    };

    let mut cname = [0u8; 16];
    cname[..bytes.len()].copy_from_slice(bytes);

    /* SAFETY: cname is NUL-terminated and init_net is the exported &init_net. */
    let dev = unsafe {
        dev_get_by_name(
            core::ptr::addr_of!(init_net).cast_mut(),
            cname.as_ptr().cast::<c_char>(),
        )
    };
    if dev.is_null() {
        return Outcome {
            result: Err(ENODEV),
            message: "err no such netdev\n",
        };
    }

    /*
     * SAFETY: the pointer variables are exported by mtkhnat.ko and only
     * populated after HNAT sets up its private state. The Option read is a
     * plain pointer-sized load; a NULL hook means HNAT is not ready.
     */
    let (hook, message) = if enable {
        (unsafe { ppe_dev_register_hook }, "ok registered\n")
    } else {
        (unsafe { ppe_dev_unregister_hook }, "ok unregistered\n")
    };

    let result = match hook {
        Some(func) => {
            /* SAFETY: dev is a live reference returned by dev_get_by_name. */
            unsafe { func(dev) };
            Ok(())
        }
        None => Err(ENXIO),
    };

    /* SAFETY: release the reference acquired by dev_get_by_name(). */
    unsafe { mtk_offload_dev_put(dev) };

    Outcome {
        result,
        message: if result.is_ok() {
            message
        } else {
            "err hnat hook not ready\n"
        },
    }
}

#[pinned_drop]
impl PinnedDrop for MtkOffloadDevice {
    fn drop(self: Pin<&mut Self>) {
        pr_info!("mtk_offload: /dev/mtk_offload closed\n");
    }
}
