#!/usr/bin/python3
"""Prepare Portal's persistent Debian login without running a desktop as root.

This runs only from Portal's privileged provisioning/pre-launch boundary.  A
completed root-era installation is imported once, without removing /root or
overwriting an independently populated desktop home.
"""

import os
import shutil
import stat
import subprocess
import sys
from pathlib import Path


USER = "desktop"
UID = GID = 1000
HOME = Path("/home/desktop")
ROOT_HOME = Path("/root")
PASSWD = Path("/etc/passwd")
GROUP = Path("/etc/group")
RUNTIME = Path("/run/user/1000")
SESSION = Path("/var/lib/localdesktop/session")
MARKER = Path("/var/lib/localdesktop/desktop-login-v1")
NSS_MARKER = Path("/var/lib/localdesktop/desktop-nss-v1")
STAGING = Path("/home/.portal-desktop-import-v1")
STAGING_SENTINEL = STAGING / ".portal-owned-staging"


def require_directory(path):
    if path.is_symlink() or (path.exists() and not path.is_dir()):
        raise RuntimeError(f"unsafe login directory: {path}")
    path.mkdir(parents=True, exist_ok=True)


def sync_directory(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def own_tree(path):
    # Used on staged copies and once on the target home before its marker.
    if path.is_dir() and not path.is_symlink():
        for child in path.iterdir():
            own_tree(child)
    os.lchown(path, UID, GID)


def clear_runtime_directory():
    """Recreate logind's per-login cleanup for this persistent PRoot rootfs."""
    for entry in RUNTIME.iterdir():
        mode = entry.lstat().st_mode
        if stat.S_ISDIR(mode):
            # rmtree does not follow symlink entries; symlinks are handled by
            # unlink below. /run/user is session IPC, never user profile data.
            shutil.rmtree(entry)
        else:
            entry.unlink()
    sync_directory(RUNTIME)


def copy_entry(source, destination):
    mode = source.lstat().st_mode
    if stat.S_ISDIR(mode):
        destination.mkdir()
        for child in source.iterdir():
            if child.name.startswith(".proot-meta-file."):
                continue
            copy_entry(child, destination / child.name)
        shutil.copystat(source, destination, follow_symlinks=False)
    elif stat.S_ISREG(mode):
        shutil.copy2(source, destination, follow_symlinks=False)
    elif stat.S_ISLNK(mode):
        destination.symlink_to(os.readlink(source))
    else:
        # Sockets/FIFOs/devices are session state, not persistent profile data.
        return False
    own_tree(destination)
    return True


def import_legacy_home():
    if MARKER.is_file():
        return
    old_home = ROOT_HOME
    if old_home.is_symlink() or not old_home.is_dir():
        raise RuntimeError("legacy root home is not a real directory")
    require_directory(STAGING)
    if not STAGING_SENTINEL.exists():
        if any(STAGING.iterdir()):
            raise RuntimeError("unrecognized legacy import staging contents")
        STAGING_SENTINEL.write_text("Portal desktop import v1\n")
    conflicts = []
    imported = 0
    def merge(source, destination, relative):
        nonlocal imported
        if destination.is_dir() and not destination.is_symlink() and source.is_dir() and not source.is_symlink():
            for child in source.iterdir():
                if child.name.startswith(".proot-meta-file."):
                    continue
                merge(child, destination / child.name, relative / child.name)
            return
        if destination.exists() or destination.is_symlink():
            conflicts.append(relative.as_posix())
            return
        # A single flat staging slot avoids following any path inherited
        # from a partially completed import.
        staged = STAGING / "entry"
        if staged.exists() or staged.is_symlink():
            # An interrupted copy is untrusted. Remove only this Portal-owned
            # staging entry, never the old or destination profile.
            if staged.is_dir() and not staged.is_symlink():
                shutil.rmtree(staged)
            else:
                staged.unlink()
        if not copy_entry(source, staged):
            return
        os.rename(staged, destination)
        sync_directory(destination.parent)
        imported += 1

    for source in old_home.iterdir():
        if source.name in ("Android", ".cache") or source.name.startswith(".proot-meta-file."):
            continue
        merge(source, HOME / source.name, Path(source.name))
    if conflicts:
        print("legacy home paths retained under /root because desktop already has them: "
              + ", ".join(conflicts), file=sys.stderr)
    # The source remains untouched. The marker is written after validation.
    return imported, conflicts


def write_marker(imported, conflicts):
    # Once committed, no later cold start may re-import old root settings.
    tmp = MARKER.with_name(MARKER.name + ".tmp")
    with tmp.open("w") as stream:
        stream.write(f"imported={imported}\nconflicts={','.join(conflicts)}\n")
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(tmp, MARKER)
    sync_directory(MARKER.parent)


def _run_as_desktop(argv):
    """Run argv as the desktop user without runuser/PAM.

    runuser aborts under the fake-root guest engines on some kernels
    ("Critical error - immediate abort" from its PAM initialization),
    even though plain setgid/setuid switching works. These probes only
    need the real uid/gid change, so drop privileges in the child
    directly instead of going through PAM.
    """
    def _drop_privileges():
        os.initgroups(USER, GID)
        os.setgid(GID)
        os.setuid(UID)

    return subprocess.run(
        argv,
        text=True,
        capture_output=True,
        preexec_fn=_drop_privileges,
    )


def prepare_account_database():
    repaired = False
    for path in (PASSWD, GROUP):
        if path.is_symlink() or not path.is_file():
            raise RuntimeError(f"unsafe Debian account database: {path}")
        # D-Bus and desktop applications must look up UID 1000. Checked on
        # every login, not once: useradd (any package that adds a system
        # user, e.g. tpm-udev's tss) rewrites these with the old file's mode
        # masked by 0666, which under PRoot reads as 0700 and lands as 0600.
        # /etc/shadow remains private and is never touched.
        if stat.S_IMODE(path.stat().st_mode) != 0o644:
            os.chmod(path, 0o644)
            repaired = True
    if NSS_MARKER.is_file() and not repaired:
        return
    for database, expected in (("passwd", "desktop:x:1000:1000:"),
                               ("group", "desktop:x:1000:")):
        result = _run_as_desktop(["/usr/bin/getent", database, USER])
        if result.returncode != 0:
            raise RuntimeError(
                f"desktop cannot resolve its Debian {database} record: "
                f"{result.stderr.strip()}"
            )
        if not result.stdout.startswith(expected):
            raise RuntimeError(f"desktop cannot resolve its Debian {database} record")
    temporary = NSS_MARKER.with_name(NSS_MARKER.name + ".tmp")
    with temporary.open("w") as stream:
        stream.write("desktop account lookup validated\n")
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, NSS_MARKER)
    sync_directory(NSS_MARKER.parent)


def validate_desktop_ownership():
    # Winland's guest engine (tawcroot/proot --root-id) reports app-owned files
    # as 0:0 with a masked mode even when uid 1000 can use them. Assert the
    # property that actually matters -- the desktop user can write the tree --
    # instead of the synthetic uid/mode reported inside the fake root.
    for path in (HOME, RUNTIME, SESSION):
        # The guest's external coreutils test reports ENOTACCESS under the
        # fake-root uid mapping even when the shell builtin (used by Plasma)
        # sees the directory as writable. Probe with the builtin.
        probe = _run_as_desktop(
            ["/bin/sh", "-c", "test -w \"$1\"", "sh", str(path)]
        )
        if probe.returncode != 0:
            raise RuntimeError(f"desktop login cannot write {path}: {probe.stderr.strip()}")


def main():
    import pwd
    import grp
    if len(sys.argv) != 2 or sys.argv[1] not in ("--prepare", "--migrate"):
        raise RuntimeError("expected --prepare or --migrate")
    if os.geteuid() != 0:
        raise RuntimeError("desktop login preparation requires guest root")
    account = pwd.getpwnam(USER)
    group = grp.getgrnam(USER)
    if (account.pw_uid, account.pw_gid, account.pw_dir, group.gr_gid) != (
        UID, GID, str(HOME), GID
    ):
        raise RuntimeError("desktop account identity does not match the shipped Debian image")
    home_prepared = MARKER.is_file()
    if home_prepared:
        if HOME.is_symlink() or not HOME.is_dir():
            raise RuntimeError("previously prepared desktop home is missing or unsafe")
    else:
        require_directory(HOME)
    require_directory(RUNTIME)
    # Unlike a normal Debian host, Portal's rootfs persists between logins.
    # Keep /run/user/1000 private and empty at the start of each Plasma login
    # so stale Wayland, D-Bus, KIO, and lock sockets cannot poison a retry.
    clear_runtime_directory()
    require_directory(SESSION)
    for path in (RUNTIME, SESSION):
        os.chown(path, UID, GID)
        os.chmod(path, 0o700)
    prepare_account_database()
    result = None
    if not home_prepared:
        os.chown(HOME, UID, GID)
        os.chmod(HOME, 0o700)
        own_tree(HOME)
    if sys.argv[1] == "--prepare" and not home_prepared:
        # First-run setup wrote its initial defaults as privileged files.
        # This mode is never used on an already completed user-owned desktop.
        result = (0, [])
    elif sys.argv[1] == "--migrate" and not home_prepared:
        # The image may already contain a desktop skeleton; make that whole
        # login tree writable before merging only missing legacy entries.
        result = import_legacy_home()
    validate_desktop_ownership()
    if result is not None:
        write_marker(*result)


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(f"Portal desktop login preparation failed: {error}", file=sys.stderr)
        sys.exit(1)
