//! Compositor-owned XWayland launch (in-process `xwayland-runner` child).
//!
//! Mirrors `smithay::xwayland::XWayland::spawn` 1:1, except the server is
//! our `xwayland-runner` executable (which dlopens `libxwayland.so`)
//! instead of an externally-located `Xwayland` binary:
//!
//! - Wayland socketpair: `wl_x11` → child env `WAYLAND_SOCKET`, `wl_me` →
//!   `insert_client` on the compositor thread (Xwayland is *under* us).
//! - X11 WM socketpair: `x_wm_x11` → argv `-wm <fd>`, `x_wm_me` kept for
//!   `X11Wm::start_wm`.
//! - X11 listen sockets bound by the compositor (unix at
//!   `{base}/.X11-unix/X<n>` for guest visibility + abstract
//!   `@/tmp/.X11-unix/X<n>` because libX11 tries abstract first) and
//!   handed over via `-listenfd <fd>` (×2, Xwayland allows 5). With
//!   `-listenfd`, Xwayland sets `NoListenAll` and skips both its own
//!   socket creation and the `/tmp` lock file (unwritable on Android).
//! - Display lock `{base}/.X<n>-lock` taken by the compositor (smithay
//!   `X11Lock` logic, relocated from `/tmp`).
//! - `-displayfd <pipe>` readiness: the child writes the display number
//!   when ready; the compositor polls the read end in `pump()`.
//!
//! Process isolation is deliberate: Xwayland's `FatalError`/`OsAbort`/
//! `xwl_give_up` paths call `exit()`/`abort()` on the whole process and it
//! installs process-global signal handlers — a crash must kill only the
//! child (observed via `waitpid`/displayfd-EOF), never the app.
//!
//! `pre_exec` is restricted to `fcntl(F_SETFD)` on precomputed fds only
//! (async-signal-safe; no allocation, no logging, no mutexes after fork).

#[cfg(feature = "smithay_android")]
use std::io::Write;
#[cfg(feature = "smithay_android")]
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
#[cfg(feature = "smithay_android")]
use std::os::unix::process::CommandExt;
#[cfg(feature = "smithay_android")]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(feature = "smithay_android")]
use std::path::Path;
#[cfg(feature = "smithay_android")]
use std::process::{Child, Command, Stdio};

/// Parameters for one XWayland launch. All paths are absolute.
#[cfg(feature = "smithay_android")]
#[derive(Debug, Clone)]
pub struct XwaylandLaunchParams {
    pub display: i32,
    /// App tmp dir (XDG_RUNTIME_DIR/TMPDIR, socket + lock base).
    pub base_dir: String,
    /// Runner executable (`nativeLibraryDir/libxwayland_runner.so`).
    pub runner_path: String,
    /// `nativeLibraryDir/libxwayland.so` (argv[1] of the runner).
    pub lib_path: String,
    /// `nativeLibraryDir` (LD_LIBRARY_PATH for `libxcvt.so`).
    pub native_lib_dir: String,
    /// xkb rules dir (`-xkbdir`, per-distro rootfs path or fallback).
    pub xkb_dir: String,
    /// Per-distro compiled-keymap dir (`XWAYLAND_XKM_DIR`).
    pub xkm_dir: String,
    /// xkbcomp executable (`XWAYLAND_XKBCOMP`, nativeLibraryDir copy).
    pub xkbcomp_path: String,
    /// Dir with swrast_dri.so + libgbm.so.1 (`LIBGL_DRIVERS_PATH`,
    /// prepended to LD_LIBRARY_PATH for the server's dlopen).
    pub dri_dir: String,
}

/// Half-open XWayland state: child spawned, waiting for `-displayfd`.
#[cfg(feature = "smithay_android")]
pub struct PendingXwayland {
    pub displayfd_recv: OwnedFd,
    pub x_wm_me: UnixStream,
    pub client: smithay::reexports::wayland_server::Client,
    /// Kept alive so the fds stay valid; the child holds its own copies.
    pub _listen_sockets: Vec<UnixListener>,
    /// Lock file guard; removes `{base}/.X<n>-lock` on drop.
    pub _lock_guard: X11LockGuard,
}

/// `{base}/.X<n>-lock` guard. Removed on drop (mirrors smithay `X11Lock`).
#[cfg(feature = "smithay_android")]
pub struct X11LockGuard {
    path: String,
}

#[cfg(feature = "smithay_android")]
impl Drop for X11LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Grab the display lock in `base_dir` (create_new + PID, steal if dead).
#[cfg(feature = "smithay_android")]
fn grab_display_lock(base_dir: &str, display: i32) -> std::io::Result<X11LockGuard> {
    let path = format!("{}/.X{}-lock", base_dir, display);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            let pid = std::process::id();
            if file.write_fmt(format_args!("{:>10}\n", pid)).is_err() {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "failed to write X11 lock pid",
                ));
            }
            log::info!("XWayland: display lock acquired {}", path);
            Ok(X11LockGuard { path })
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // Possibly a stale lock: steal it only if the owner is dead.
            let pid: i32 = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .trim()
                .parse()
                .unwrap_or(-1);
            if pid > 0 {
                // Probe liveness with a null signal; ESRCH means dead.
                // std-only (nix here lacks the signal/process features).
                let alive = unsafe {
                    if libc::kill(pid, 0) == 0 {
                        true
                    } else {
                        std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
                    }
                };
                if alive {
                    log::warn!("XWayland: display :{} locked by live pid {}", display, pid);
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::AddrInUse,
                        "X11 display lock held by live process",
                    ));
                }
            }
            log::warn!("XWayland: stealing stale display lock {}", path);
            let _ = std::fs::remove_file(&path);
            grab_display_lock(base_dir, display)
        }
        Err(e) => Err(e),
    }
}

/// Bind the X11 unix listen socket at `{base}/.X11-unix/X<n>`.
#[cfg(feature = "smithay_android")]
fn bind_unix_socket(base_dir: &str, display: i32) -> std::io::Result<UnixListener> {
    let dir = format!("{}/.X11-unix", base_dir);
    std::fs::create_dir_all(&dir)?;
    let path = format!("{}/X{}", dir, display);
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    log::info!("XWayland: bound X11 unix socket {}", path);
    Ok(listener)
}

/// Bind the X11 abstract listen socket `@/tmp/.X11-unix/X<n>`.
///
/// Required, not optional: libX11/libxcb try the abstract name FIRST and
/// fail fast (`unable to open display`) when nothing is bound there, even
/// if the filesystem socket is listening. Mirrors smithay's
/// `open_abstract_socket=true` default and niri's abstract bind. The
/// abstract namespace needs no filesystem access (no /tmp writes).
#[cfg(feature = "smithay_android")]
fn bind_abstract_socket(display: i32) -> std::io::Result<UnixListener> {
    use nix::sys::socket::{bind, listen, socket, AddressFamily, Backlog, SockFlag, SockType, UnixAddr};
    use std::os::fd::{FromRawFd, IntoRawFd};
    let name = format!("/tmp/.X11-unix/X{}", display);
    let addr = UnixAddr::new_abstract(name.as_bytes()).map_err(std::io::Error::from)?;
    let fd = socket(
        AddressFamily::Unix,
        SockType::Stream,
        SockFlag::SOCK_CLOEXEC,
        None,
    )
    .map_err(std::io::Error::from)?;
    if let Err(e) = bind(fd.as_raw_fd(), &addr) {
        return Err(std::io::Error::from(e));
    }
    listen(&fd, Backlog::new(128).map_err(std::io::Error::from)?)
        .map_err(std::io::Error::from)?;
    // SAFETY: fd is a valid owned listening socket; transfer to std.
    let raw = fd.into_raw_fd();
    let listener = unsafe { UnixListener::from_raw_fd(raw) };
    log::info!("XWayland: bound X11 abstract socket @{}", name);
    Ok(listener)
}

/// Clear CLOEXEC on a raw fd. Only fcntl — async-signal-safe.
#[cfg(feature = "smithay_android")]
fn unset_cloexec(fd: std::os::unix::io::RawFd) {
    // SAFETY: borrowing a known-live fd only to clear FD_CLOEXEC.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd as _) };
    let _ = nix::fcntl::fcntl(
        borrowed,
        nix::fcntl::FcntlArg::F_SETFD(nix::fcntl::FdFlag::empty()),
    );
}

/// Launch the XWayland child. Must run on the compositor thread (inserts
/// the Wayland client into the display before the child can roundtrip).
///
/// Returns the pending state; readiness completes when `-displayfd`
/// becomes readable (polled from `pump()`).
#[cfg(feature = "smithay_android")]
pub fn launch_xwayland(
    dh: &smithay::reexports::wayland_server::DisplayHandle,
    params: &XwaylandLaunchParams,
) -> std::io::Result<(PendingXwayland, Child)> {
    use smithay::utils::user_data::UserDataMap;
    use smithay::wayland::compositor::CompositorClientState;
    use smithay::xwayland::XWaylandClientData;

    let display = params.display;
    for p in [
        &params.runner_path,
        &params.lib_path,
        &params.xkbcomp_path,
    ] {
        if !Path::new(p).is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("XWayland launcher input missing: {}", p),
            ));
        }
    }
    std::fs::create_dir_all(&params.xkm_dir)?;
    std::fs::create_dir_all(&params.base_dir)?;

    // 1. Socketpairs: WM + Wayland (smithay spawn order).
    let (x_wm_x11, x_wm_me) = UnixStream::pair()?;
    let (wl_x11, wl_me) = UnixStream::pair()?;

    // 2. Compositor-bound X11 listen sockets + display lock.
    // unix (filesystem, guest-visible) + abstract (libX11 tries it first).
    let lock_guard = grab_display_lock(&params.base_dir, display)?;
    let listen_unix = bind_unix_socket(&params.base_dir, display)?;
    let listen_abstract = bind_abstract_socket(display)?;

    // 3. Readiness pipe (read end NONBLOCK for pump polling).
    let (displayfd_recv, displayfd_send): (OwnedFd, OwnedFd) =
        nix::unistd::pipe().map_err(|e| std::io::Error::from_raw_os_error(e as i32))?;
    nix::fcntl::fcntl(
        &displayfd_recv,
        nix::fcntl::FcntlArg::F_SETFL(nix::fcntl::OFlag::O_NONBLOCK),
    )
    .map_err(|e| std::io::Error::from_raw_os_error(e as i32))?;

    let wm_fd = x_wm_x11.as_raw_fd();
    let wl_fd = wl_x11.as_raw_fd();
    let pipe_fd = displayfd_send.as_raw_fd();
    let listen_unix_fd = listen_unix.as_raw_fd();
    let listen_abstract_fd = listen_abstract.as_raw_fd();

    // 4. Insert the client BEFORE spawning (XWayland never starts up at
    //    all unless it can roundtrip with wayland — smithay spawn note).
    let mut dh = dh.clone();
    let client = dh.insert_client(
        wl_me,
        std::sync::Arc::new(XWaylandClientData::new(
            CompositorClientState::default(),
            UserDataMap::new(),
            None,
        )),
    )?;
    // The real Child handle is attached below by replacing the data? No —
    // ClientData is fixed at insert; the disconnect waiter uses
    // XWaylandClientData.child which stays None here. Child liveness is
    // tracked by the compositor via waitpid/displayfd instead (documented
    // divergence: no in-process wait thread needed for relaunch logic).

    // Child stdio goes to {base}/xwayland.log in APPEND mode: every
    // relaunch used to truncate it, destroying the previous session's
    // crash evidence (the exact lines needed to diagnose server deaths).
    // A session separator is logged by the caller on each launch.
    // NEVER inherit: on Android the child's stderr would vanish, and the
    // X server's fatal-error lines are the only post-mortem we get.
    let log_path = format!("{}/xwayland.log", params.base_dir);
    let mut log_file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| {
            std::io::Error::new(
                e.kind(),
                format!("cannot open XWayland log {}: {}", log_path, e),
            )
        })?;
    {
        use std::io::Write;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(log_file, "=== XWayland launch epoch={} ===", now);
    }
    let log_err = log_file.try_clone()?;

    // 5. Spawn the runner child. Env is per-child only — the parent's
    //    global environ is never touched (no setenv race by construction).
    let mut command = Command::new(&params.runner_path);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(log_err))
        .arg(&params.lib_path)
        .arg("Xwayland")
        .arg(format!(":{}", display))
        .arg("-rootless")
        .arg("-terminate")
        .arg("10")
        .arg("-shm")
        .arg("-wm")
        .arg(wm_fd.to_string())
        .arg("-displayfd")
        .arg(pipe_fd.to_string())
        .arg("-listenfd")
        .arg(listen_unix_fd.to_string())
        .arg("-listenfd")
        .arg(listen_abstract_fd.to_string())
        .arg("-xkbdir")
        .arg(&params.xkb_dir)
        .env("WAYLAND_SOCKET", wl_fd.to_string())
        .env("XDG_RUNTIME_DIR", &params.base_dir)
        .env("TMPDIR", &params.base_dir)
        .env("DISPLAY", format!(":{}", display))
        .env("XWAYLAND_XKM_DIR", &params.xkm_dir)
        .env("XWAYLAND_XKBCOMP", &params.xkbcomp_path)
        // TEST INSTRUMENTATION (DRI3 bring-up): per-import log lines from
        // the CPU DRI3 backend (modifier/dims). Import-time only, low
        // volume; remove or gate once the backend is proven.
        .env("XWAYLAND_DRI3_DEBUG", "1")
        // STRIDE DIAGNOSTIC (Present SEGV triage): the C server enables
        // the XWAYLAND_ALIGN_STRIDE fix only when this flag file exists,
        // so one build serves both controlled runs (without = prove the
        // cause, with = test the fix). Touch it via su before app start.
        .env(
            "XWAYLAND_ALIGN_STRIDE",
            if std::path::Path::new(&format!("{}/xwayland-align-stride", &params.base_dir)).exists() {
                "1"
            } else {
                "0"
            },
        )
        // Mesa swrast DRI driver for server-side GLX visuals. The .so is
        // dlopen'd by path, but its DT_NEEDED libgbm.so.1 resolves via
        // the loader search path, hence the prepend (native second keeps
        // libxcvt.so resolving as before).
        .env("LIBGL_DRIVERS_PATH", &params.dri_dir)
        .env(
            "LD_LIBRARY_PATH",
            format!("{}:{}", &params.dri_dir, &params.native_lib_dir),
        );

    // pre_exec: fcntl-only on precomputed fds (async-signal-safe).
    let pass_fds = vec![wl_fd, wm_fd, pipe_fd, listen_unix_fd, listen_abstract_fd];
    unsafe {
        command.pre_exec(move || {
            for &fd in &pass_fds {
                unset_cloexec(fd);
            }
            Ok(())
        });
    }

    log::info!(
        "XWayland: spawning runner {} :{} (xkb={}, xkm={})",
        params.runner_path,
        display,
        params.xkb_dir,
        params.xkm_dir,
    );
    let child = command.spawn()?;
    // Parent ends deliberately dropped here; the child holds its copies.
    drop(x_wm_x11);
    drop(wl_x11);
    drop(displayfd_send);

    Ok((
        PendingXwayland {
            displayfd_recv,
            x_wm_me,
            client,
            _listen_sockets: vec![listen_unix, listen_abstract],
            _lock_guard: lock_guard,
        },
        child,
    ))
}

/// Non-blocking readiness probe: returns true once the child wrote the
/// display number line. Mirrors smithay `Instance::take_socket`.
#[cfg(feature = "smithay_android")]
pub fn poll_displayfd_ready(fd: &OwnedFd) -> std::io::Result<bool> {
    use std::os::fd::AsFd;
    let mut buf = [0u8; 64];
    loop {
        match nix::unistd::read(fd.as_fd(), &mut buf) {
            Ok(0) => return Ok(false), // writer closed without newline
            Ok(len) => {
                if buf[..len].contains(&b'\n') {
                    return Ok(true);
                }
            }
            Err(nix::errno::Errno::EAGAIN) => return Ok(false),
            Err(e) => return Err(std::io::Error::from_raw_os_error(e as i32)),
        }
    }
}
