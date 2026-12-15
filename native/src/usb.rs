use std::os::fd::FromRawFd;
use std::sync::Mutex;

static ACTIVE_FD: Mutex<Option<std::os::fd::OwnedFd>> = Mutex::new(None);

/// Take ownership of a dup of the caller's fd: the Kotlin side closes its
/// UsbDeviceConnection right after this call, so the raw number would
/// dangle (EBADF / reuse race) without our own dup.
pub fn init(fd: i32) {
    let duped = unsafe { libc::dup(fd) };
    if duped < 0 {
        log::error!("USB: dup({}) failed, cannot bridge device", fd);
        return;
    }
    let owned = unsafe { std::os::fd::OwnedFd::from_raw_fd(duped) };
    if let Ok(mut guard) = ACTIVE_FD.lock() {
        *guard = Some(owned);
    }
    log::info!("USB: device fd duped and held (stub: libusb session not wired yet)");

    // In a real implementation with libusb-1.0, we would:
    // 1. libusb_init(&context)
    // 2. libusb_wrap_sys_device(context, duped_fd, &handle)
    // 3. Process USB requests from the Linux distro side.
}

pub fn shutdown() {
    if let Ok(mut guard) = ACTIVE_FD.lock() {
        if guard.take().is_some() {
            log::info!("USB: bridged fd released");
        }
    }
    log::info!("USB: Shutdown requested; cleaning up active USB bridge state");
}
