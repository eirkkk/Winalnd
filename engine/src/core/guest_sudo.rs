//! Passwordless `sudo` for the guest's `desktop` account.
//!
//! The guest is a stock Debian userland whose only login has no password, so
//! `sudo apt install <anything>` has to work without one. Four separate
//! things must hold for that; each was measured on the device (the check
//! fails with a different message when any one of them is missing):
//!
//! * `sudo` needs its setuid bit. PRoot's `fake_id0` emulates setuid on
//!   `execve` (from the file's real mode, or from the mode PRoot's metadata
//!   records when dpkg installed it), but Winland's image extraction strips
//!   the bit, and without it sudo stays uid 1000 and refuses to run.
//! * PAM's account check needs `/etc/shadow` entries for `root` and
//!   `desktop`; the image ships none, so sudo reports
//!   "account validation failure, is your account locked?".
//! * `desktop` must belong to the `sudo` group, which `/etc/sudoers`
//!   already grants (with a password).
//! * `/etc/sudoers.d/winland-desktop` drops that password: the account has none
//!   to type, and the guest is not a security boundary (every guest process
//!   runs as the same Android uid).
//!
//! The sync is idempotent and never overwrites what a user changed: existing
//! account entries are kept, and a sudoers drop-in that already exists is left
//! as it is. It only edits Winland's own image defaults, never packages, and
//! installs nothing. The image builder (`scripts/build_debian_rootfs.py`)
//! ships the group and drop-in too, so a new install starts with them; this
//! runs on every launch so existing installs converge (and to restore the
//! setuid bit and shadow entries no image can carry).

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const DESKTOP_USER: &str = "desktop";
pub const SUDO_GROUP: &str = "sudo";
/// Debian's `base-passwd` reserves gid 27 for `sudo`.
pub const SUDO_GID: u32 = 27;
pub const SUDOERS_DROPIN_RELATIVE: &str = "etc/sudoers.d/winland-desktop";
/// Must stay byte-identical to `SUDOERS_DROPIN` in
/// `scripts/build_debian_rootfs.py` (tests/guest_access.rs checks it).
pub const SUDOERS_DROPIN: &str =
    "# Managed by Winland: the desktop account has no password, so sudo asks for none.\n\
%sudo ALL=(ALL:ALL) NOPASSWD: ALL\n";

/// What one pass changed and what it could not do.
#[derive(Debug, Default)]
pub struct SudoAccessReport {
    pub changed: Vec<&'static str>,
    pub failed: Vec<(&'static str, io::Error)>,
}

/// Bring `fs_root`'s account databases, `sudo` binary and sudoers drop-in to
/// the state described in the module docs. Each step is independent: one
/// failing (a missing file, a read-only tree) does not skip the others.
pub fn sync_sudo_access(fs_root: &Path) -> SudoAccessReport {
    let mut report = SudoAccessReport::default();
    let mut record = |step: &'static str, result: io::Result<bool>| match result {
        Ok(true) => report.changed.push(step),
        Ok(false) => {}
        Err(error) => report.failed.push((step, error)),
    };

    let passwd = fs::read_to_string(fs_root.join("etc/passwd")).unwrap_or_default();
    record(
        "group",
        edit_file(&fs_root.join("etc/group"), ensure_group_member),
    );
    record(
        "gshadow",
        edit_file(&fs_root.join("etc/gshadow"), ensure_gshadow_member),
    );
    // The image ships no /etc/shadow. Installs used to get one from the apt
    // run first setup did for xdg-desktop-portal; with those packages baked
    // into the image nothing creates it, so it is created here.
    record(
        "shadow",
        create_missing(&fs_root.join("etc/shadow"), 0o640).and_then(|created| {
            let edited = edit_file(&fs_root.join("etc/shadow"), |text| {
                ensure_shadow_entries(text, &passwd, days_since_epoch())
            })?;
            Ok(created || edited)
        }),
    );
    record("setuid", ensure_setuid(&fs_root.join("usr/bin/sudo")));
    record("sudoers", ensure_sudoers_dropin(fs_root));
    // The main sudoers file, its directory and every drop-in must also
    // present as root-owned mode 0440 in the guest view. Host-side
    // extraction leaves them owned by the app uid with no fakeown
    // metadata, so sudo refuses to open /etc/sudoers at all
    // ("unable to open /etc/sudoers: Permission denied") - the mode
    // and the .proot-meta-file sidecars are what the guest sees.
    record("sudoers-main", ensure_sudoers_main(fs_root));
    record("sudoers-dropins", ensure_sudoers_dropins(fs_root));
    record("sudoers-dir", ensure_sudoers_dir(fs_root));
    record("sudo-meta", ensure_sudo_binary_meta(fs_root));
    record("sudo-conf", ensure_sudo_conf(fs_root));
    record(
        "hosts",
        create_missing(&fs_root.join("etc/hosts"), 0o644).and_then(|created| {
            let hostname = host_hostname();
            let edited = edit_file(&fs_root.join("etc/hosts"), |text| {
                ensure_hosts_entries(text, &hostname)
            })?;
            Ok(created || edited)
        }),
    );
    report
}

/// Write (or correct) the fakeown sidecar for `rel` under `fs_root`:
/// "<mode octal>\n0\n0\n" next to the file, PRoot/tawcroot format.
/// Returns whether the sidecar changed.
/// Prefix of every PRoot/tawcroot fakeown sidecar. A sidecar must never
/// get a sidecar of its own: the drop-in/metadata sweeps skip these names
/// (an earlier build wrote `.proot-meta-file.<meta>.meta` layers on every
/// launch, and the accumulated files are removed when seen again).
const META_PREFIX: &str = ".proot-meta-file.";
const BOGUS_META_PREFIX: &str = ".proot-meta-file..proot-meta-file.";

fn write_meta(fs_root: &Path, rel: &str, mode_octal: &str) -> io::Result<bool> {
    let target = fs_root.join(rel);
    let Some(name) = target.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Ok(false);
    };
    if name.starts_with(META_PREFIX) {
        return Ok(false);
    }
    let Some(parent) = target.parent() else {
        return Ok(false);
    };
    if !parent.is_dir() {
        return Ok(false);
    }
    let meta = parent.join(format!(".proot-meta-file.{name}.meta"));
    let desired = format!("{mode_octal}\n0\n0\n");
    if fs::read_to_string(&meta).ok().as_deref() == Some(desired.as_str()) {
        return Ok(false);
    }
    let temporary = sibling_temporary(&meta);
    fs::write(&temporary, &desired)?;
    fs::rename(&temporary, &meta).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(true)
}

/// Set `path`'s real mode bits to exactly `mode` (sudoers policy).
fn ensure_mode(path: &Path, mode: u32) -> io::Result<bool> {
    let current = fs::metadata(path)?.permissions().mode() & 0o7777;
    if current == mode {
        return Ok(false);
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(true)
}

fn ensure_sudoers_main(fs_root: &Path) -> io::Result<bool> {
    let path = fs_root.join("etc/sudoers");
    if !path.is_file() {
        return Ok(false);
    }
    let mut changed = ensure_mode(&path, 0o440)?;
    changed |= write_meta(fs_root, "etc/sudoers", "440")?;
    Ok(changed)
}

fn ensure_sudoers_dir(fs_root: &Path) -> io::Result<bool> {
    let path = fs_root.join("etc/sudoers.d");
    if !path.is_dir() {
        return Ok(false);
    }
    let mut changed = ensure_mode(&path, 0o550)?;
    changed |= write_meta(fs_root, "etc/sudoers.d", "550")?;
    Ok(changed)
}

fn ensure_sudoers_dropins(fs_root: &Path) -> io::Result<bool> {
    let dir = fs_root.join("etc/sudoers.d");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    // The final directory mode is 0550 (no owner write), which would
    // block creating the sidecars below; open it up, write, relock.
    let dir_mode = fs::metadata(&dir)?.permissions().mode() & 0o7777;
    let opened = dir_mode & 0o200 == 0;
    if opened {
        fs::set_permissions(&dir, fs::Permissions::from_mode(dir_mode | 0o200))?;
    }
    let mut changed = false;
    let mut first_error: Option<io::Error> = None;
    for entry in entries {
        let result = (|| -> io::Result<bool> {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(BOGUS_META_PREFIX) {
                fs::remove_file(entry.path())?;
                return Ok(true);
            }
            if name.starts_with(META_PREFIX) || !entry.file_type()?.is_file() {
                return Ok(false);
            }
            let path = entry.path();
            let mut file_changed = ensure_mode(&path, 0o440)?;
            if let Ok(rel) = path.strip_prefix(fs_root) {
                file_changed |= write_meta(fs_root, &rel.to_string_lossy(), "440")?;
            }
            Ok(file_changed)
        })();
        match result {
            Ok(c) => changed |= c,
            Err(e) => {
                if first_error.is_none() {
                    first_error = Some(e);
                }
            }
        }
    }
    if opened {
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(dir_mode));
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(changed),
    }
}

fn ensure_sudo_binary_meta(fs_root: &Path) -> io::Result<bool> {
    let sudo = fs_root.join("usr/bin/sudo");
    if !sudo.exists() {
        return Ok(false);
    }
    let mut changed = false;
    let mode = fs::metadata(&sudo)?.permissions().mode() & 0o7777;
    changed |= write_meta(fs_root, "usr/bin/sudo", &format!("{mode:o}"))?;
    // Ubuntu links /usr/bin/sudo -> /etc/alternatives/sudo -> the real
    // binary; the guest execs through the symlink, so the target needs
    // its sidecar too.
    if let Ok(canon) = fs::canonicalize(&sudo) {
        let root_canon = fs::canonicalize(fs_root).unwrap_or_else(|_| fs_root.to_path_buf());
        if let Ok(rel) = canon.strip_prefix(&root_canon) {
            let target_mode = fs::metadata(&canon)?.permissions().mode() & 0o7777;
            changed |= write_meta(fs_root, &rel.to_string_lossy(), &format!("{target_mode:o}"))?;
        }
    }
    Ok(changed)
}

/// Minimal `/etc/sudo.conf` for guests whose image lost the file (both
/// shipped rootfs lost it during extraction). Naming the policy and I/O
/// plugins explicitly keeps sudo off the audit plugin, whose netlink
/// initialization cannot work under proot/chroot.
const MINIMAL_SUDO_CONF: &str = "# Winland: the sudoers audit plugin cannot initialize under\n\
# proot/chroot (no audit netlink), so load only the policy and\n\
# I/O plugins.\n\
Plugin sudoers_policy sudoers.so\n\
Plugin sudoers_io sudoers.so\n";

fn ensure_sudo_conf(fs_root: &Path) -> io::Result<bool> {
    let path = fs_root.join("etc/sudo.conf");
    let mut changed = false;
    if !path.is_file() && fs_root.join("etc/sudoers").is_file() {
        let temporary = sibling_temporary(&path);
        fs::write(&temporary, MINIMAL_SUDO_CONF)?;
        set_mode(&temporary, 0o644)?;
        fs::rename(&temporary, &path).inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })?;
        changed = true;
    }
    if !path.is_file() {
        return Ok(changed);
    }
    changed |= write_meta(fs_root, "etc/sudo.conf", "644")?;
    let edited = edit_file(&path, strip_audit_plugin)?;
    Ok(changed || edited)
}

/// `/etc/hosts`: sudo resolves the machine's nodename (inherited from the
/// Android host under proot) for its host rules and warns "unable to
/// resolve host" when no row matches. Make sure `localhost` and the
/// host's own name are present. `None` when nothing needs to change.
pub fn ensure_hosts_entries(text: &str, hostname: &str) -> Option<String> {
    let has_token = |needle: &str| {
        text.lines()
            .any(|line| line.split_whitespace().any(|token| token == needle))
    };
    let mut out = text.to_owned();
    let mut append = |line: &str| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    };
    if !has_token("localhost") {
        append("127.0.0.1 localhost");
    }
    if !hostname.is_empty() && !has_token(hostname) {
        append(&format!("127.0.1.1 {hostname}"));
    }
    (out != text).then_some(out)
}

/// This host's nodename as the guest inherits it (`/proc/sys/kernel/hostname`
/// on Android carries the device hostname proot passes through as uname).
fn host_hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

/// Remove `sudoers_audit` plugin lines from sudo.conf text: the audit
/// plugin cannot initialize under proot/tawcroot (no audit netlink),
/// and its failure noise accompanies every sudo invocation.
/// `None` when nothing needs to change.
pub fn strip_audit_plugin(text: &str) -> Option<String> {
    if !text.contains("sudoers_audit") {
        return None;
    }
    let kept: Vec<String> = text
        .lines()
        .filter(|line| !line.contains("sudoers_audit"))
        .map(str::to_owned)
        .collect();
    Some(kept.join("\n") + "\n")
}

/// Read `path`, and when `edit` yields new text write it back atomically with
/// the file's own permissions. A missing file is not an error: the account
/// databases only exist once the image has been configured.
fn edit_file(path: &Path, edit: impl FnOnce(&str) -> Option<String>) -> io::Result<bool> {
    let text = match read_guest_private(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let Some(updated) = edit(&text) else {
        return Ok(false);
    };
    let permissions = fs::metadata(path)?.permissions();
    let temporary = sibling_temporary(path);
    fs::write(&temporary, updated)?;
    fs::set_permissions(&temporary, permissions)?;
    // PRoot keys its ownership/mode metadata by path, so a rename keeps
    // reporting the file as root-owned with its original mode.
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(true)
}

/// Read a file the app owns but Debian installs without owner read, such as
/// `/etc/gshadow` (mode 000, which only root could read), restoring its mode.
fn read_guest_private(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let original = fs::metadata(path)?.permissions();
            let mut readable = original.clone();
            readable.set_mode(original.mode() | 0o400);
            fs::set_permissions(path, readable)?;
            let text = fs::read_to_string(path);
            fs::set_permissions(path, original)?;
            text
        }
        result => result,
    }
}

/// Create `path` empty with `mode` when it does not exist, so `edit_file`
/// can fill it. Only when its directory exists: a tree without `/etc` is not
/// a configured image.
fn create_missing(path: &Path, mode: u32) -> io::Result<bool> {
    if fs::symlink_metadata(path).is_ok() || !path.parent().is_some_and(Path::is_dir) {
        return Ok(false);
    }
    let temporary = sibling_temporary(path);
    fs::write(&temporary, "")?;
    set_mode(&temporary, mode)?;
    fs::rename(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(true)
}

fn sibling_temporary(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.portal-tmp"))
}

/// `/etc/group`: make `desktop` a member of `sudo`, creating the group when
/// it is missing. `None` when nothing needs to change.
pub fn ensure_group_member(text: &str) -> Option<String> {
    ensure_member(text, || {
        let gid = free_gid(text);
        format!("{SUDO_GROUP}:x:{gid}:{DESKTOP_USER}")
    })
}

/// `/etc/gshadow` mirrors the member list. It is only updated when it
/// already has a `sudo` entry: a missing gshadow line is harmless to sudo,
/// and creating one would be guessing at the file's state.
pub fn ensure_gshadow_member(text: &str) -> Option<String> {
    text.lines()
        .any(|line| line.split(':').next() == Some(SUDO_GROUP))
        .then(|| ensure_member(text, String::new))
        .flatten()
}

/// Add `DESKTOP_USER` to the member list (the fourth field, in both
/// `/etc/group` and `/etc/gshadow`) of the `sudo` line, or append
/// `new_line()` when there is no such line.
fn ensure_member(text: &str, new_line: impl FnOnce() -> String) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    match lines
        .iter()
        .position(|line| line.split(':').next() == Some(SUDO_GROUP))
    {
        Some(index) => {
            let mut fields: Vec<&str> = lines[index].split(':').collect();
            if fields.len() != 4 {
                // Not a well-formed record: leave the user's file alone.
                return None;
            }
            let mut members: Vec<&str> = fields[3]
                .split(',')
                .filter(|member| !member.is_empty())
                .collect();
            if members.contains(&DESKTOP_USER) {
                return None;
            }
            members.push(DESKTOP_USER);
            let joined = members.join(",");
            fields[3] = &joined;
            lines[index] = fields.join(":");
        }
        None => lines.push(new_line()),
    }
    Some(lines.join("\n") + "\n")
}

/// The gid for a `sudo` group that has to be created: Debian's fixed 27,
/// unless another group already uses it, then the highest free system gid.
fn free_gid(group_text: &str) -> u32 {
    let used: Vec<u32> = group_text
        .lines()
        .filter_map(|line| line.split(':').nth(2)?.parse().ok())
        .collect();
    if !used.contains(&SUDO_GID) {
        return SUDO_GID;
    }
    (100..=999)
        .rev()
        .find(|gid| !used.contains(gid))
        .unwrap_or(SUDO_GID)
}

/// `/etc/shadow`: a locked (`*`) entry for `root` and `desktop` when the
/// passwd database has the account but shadow has no line for it. Existing
/// lines are never modified. `None` when nothing needs to change.
pub fn ensure_shadow_entries(text: &str, passwd: &str, last_change_days: u64) -> Option<String> {
    let mut updated = text.to_owned();
    for user in ["root", DESKTOP_USER] {
        let in_passwd = passwd
            .lines()
            .any(|line| line.split(':').next() == Some(user));
        let in_shadow = text
            .lines()
            .any(|line| line.split(':').next() == Some(user));
        if in_passwd && !in_shadow {
            if !updated.is_empty() && !updated.ends_with('\n') {
                updated.push('\n');
            }
            updated.push_str(&format!("{user}:*:{last_change_days}:0:99999:7:::\n"));
        }
    }
    (updated != text).then_some(updated)
}

fn days_since_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() / 86_400)
        .unwrap_or(0)
}

/// Give `/usr/bin/sudo` the setuid bit PRoot's `fake_id0` looks for. Absent
/// file (sudo not installed) is fine. A binary dpkg installed under PRoot
/// carries the bit in PRoot's metadata instead and keeps working with this
/// one added on top.
#[cfg(unix)]
fn ensure_setuid(path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    let mode = match fs::metadata(path) {
        Ok(metadata) => metadata.permissions().mode(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if mode & 0o4000 != 0 {
        return Ok(false);
    }
    fs::set_permissions(path, fs::Permissions::from_mode((mode & 0o7777) | 0o4000))?;
    Ok(true)
}

#[cfg(not(unix))]
fn ensure_setuid(_: &Path) -> io::Result<bool> {
    Ok(false)
}

/// Install the passwordless drop-in unless a file already stands there
/// (whatever its content, so a user's edit is never overwritten) or sudo is
/// not installed.
fn ensure_sudoers_dropin(fs_root: &Path) -> io::Result<bool> {
    let dropin = fs_root.join(SUDOERS_DROPIN_RELATIVE);
    if fs::symlink_metadata(&dropin).is_ok() {
        return Ok(false);
    }
    let directory = dropin.parent().expect("drop-in path has a parent");
    if !directory.is_dir() {
        return Ok(false);
    }
    // sudo skips include-dir files whose names contain a dot, so a
    // half-written temporary can never be read as policy.
    let temporary = sibling_temporary(&dropin);
    fs::write(&temporary, SUDOERS_DROPIN)?;
    set_read_only_mode(&temporary)?;
    fs::rename(&temporary, &dropin).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(true)
}

/// sudo insists on mode 0440 (no write for group/other).
fn set_read_only_mode(path: &Path) -> io::Result<()> {
    set_mode(path, 0o440)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_audit_removes_only_audit_lines() {
        let text = "Plugin sudoers_audit sudoers_audit.so\nPlugin sudoersPam sudoers_pam.so\n";
        let out = strip_audit_plugin(text).expect("changed");
        assert!(!out.contains("sudoers_audit") || out.contains("sudoers_pam"));
        assert!(out.contains("sudoers_pam"));
        assert_eq!(strip_audit_plugin("Plugin sudoersPam x.so\n"), None);
    }

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "winland-guest-sudo-test-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("etc/sudoers.d")).expect("mkdir");
        dir
    }

    #[test]
    fn sudoers_main_gets_mode_and_meta() {
        let root = temp_root("main");
        let sudoers = root.join("etc/sudoers");
        fs::write(&sudoers, "%sudo ALL=(ALL:ALL) ALL\n").expect("write");
        fs::set_permissions(&sudoers, fs::Permissions::from_mode(0o644)).expect("chmod");
        assert!(ensure_sudoers_main(&root).expect("sync"));
        assert_eq!(
            fs::metadata(&sudoers).expect("meta").permissions().mode() & 0o7777,
            0o440
        );
        assert_eq!(
            fs::read_to_string(root.join("etc/.proot-meta-file.sudoers.meta")).expect("read meta"),
            "440\n0\n0\n"
        );
        // Idempotent second pass.
        assert!(!ensure_sudoers_main(&root).expect("sync2"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dropins_get_meta_and_mode() {
        let root = temp_root("dropin");
        let drop = root.join("etc/sudoers.d/90-winland");
        fs::write(&drop, "winland ALL=(ALL) NOPASSWD: ALL\n").expect("write");
        fs::set_permissions(&drop, fs::Permissions::from_mode(0o666)).expect("chmod");
        assert!(ensure_sudoers_dropins(&root).expect("sync"));
        assert_eq!(
            fs::read_to_string(root.join("etc/sudoers.d/.proot-meta-file.90-winland.meta"))
                .expect("read meta"),
            "440\n0\n0\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dropins_skip_sidecars_and_remove_bogus_double_metas() {
        let root = temp_root("bogusmeta");
        let dir = root.join("etc/sudoers.d");
        fs::write(dir.join("90-winland"), "winland ALL=(ALL) NOPASSWD: ALL\n").expect("write");
        fs::write(dir.join(".proot-meta-file.90-winland.meta"), "440\n0\n0\n").expect("meta");
        let bogus = dir.join(".proot-meta-file..proot-meta-file.90-winland.meta.meta");
        fs::write(&bogus, "440\n0\n0\n").expect("bogus");
        assert!(ensure_sudoers_dropins(&root).expect("sync"));
        assert!(!bogus.exists(), "bogus meta-of-meta removed");
        assert!(
            !dir.join(".proot-meta-file..proot-meta-file.90-winland.meta.meta").exists(),
            "no meta-of-meta recreated"
        );
        // Second pass is a no-op and still creates nothing bogus.
        assert!(!ensure_sudoers_dropins(&root).expect("sync2"));
        assert_eq!(
            fs::read_to_string(dir.join(".proot-meta-file.90-winland.meta")).expect("read meta"),
            "440\n0\n0\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sudo_conf_created_when_missing() {
        let root = temp_root("sudoconf");
        fs::write(root.join("etc/sudoers"), "%sudo ALL=(ALL:ALL) ALL\n").expect("write");
        assert!(ensure_sudo_conf(&root).expect("sync"));
        let text = fs::read_to_string(root.join("etc/sudo.conf")).expect("read conf");
        assert!(text.contains("Plugin sudoers_policy sudoers.so"), "policy plugin: {text}");
        assert!(text.contains("Plugin sudoers_io sudoers.so"), "io plugin: {text}");
        assert!(!text.contains("sudoers_audit"), "no audit plugin: {text}");
        assert_eq!(
            fs::read_to_string(root.join("etc/.proot-meta-file.sudo.conf.meta")).expect("meta"),
            "644\n0\n0\n"
        );
        assert!(!ensure_sudo_conf(&root).expect("sync2"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hosts_entries_appended_only_when_missing() {
        let out = ensure_hosts_entries("", "kali").expect("appended");
        assert!(out.contains("127.0.0.1 localhost"), "localhost row: {out}");
        assert!(out.contains("127.0.1.1 kali"), "hostname row: {out}");
        let full = "127.0.0.1 localhost\n127.0.1.1 kali\n";
        assert_eq!(ensure_hosts_entries(full, "kali"), None);
        assert_eq!(ensure_hosts_entries(full, ""), None);
        let partial = ensure_hosts_entries("127.0.0.1 localhost\n", "kali").expect("hostname");
        assert!(partial.contains("127.0.1.1 kali"), "hostname row: {partial}");
        assert!(!partial.contains("127.0.0.1 localhost\n127.0.0.1"), "no dup localhost");
    }
}
