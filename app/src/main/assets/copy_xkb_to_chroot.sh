#!/system/bin/sh
# Copy xkb keymap files into chroot if missing
set -eu
[ $# -eq 1 ] || { echo "usage: $0 <chroot-dir>" >&2; exit 1; }
case "$1" in /*) ;; *) echo "chroot dir must be absolute: $1" >&2; exit 1;; esac
CHROOT_XKB_DIR="${1%/}/usr/share/X11/xkb"
SRC_XKB_DIR="/data/data/com.winland.server/xkb"
[ -d "$SRC_XKB_DIR" ] || exit 0
mkdir -p "$CHROOT_XKB_DIR"
# -n: never clobber guest-customized keymaps
cp -rn "$SRC_XKB_DIR"/. "$CHROOT_XKB_DIR"/
