#!/bin/sh
# Managed by Winland. Re-applies Winland's Firefox preferences (the autoconfig
# that forces GPU compositing) to every Mozilla browser installed under
# /usr/lib.
#
# dpkg runs it after every install, upgrade, reinstall and removal
# (/etc/dpkg/dpkg.cfg.d/winland-firefox-prefs), so Mozilla's own `firefox`
# package, firefox-beta/-devedition/-nightly, or an upgrade of any of them is
# covered without restarting Winland. It is also safe to run by hand.
#
# An optional argument is a root directory to operate under (for tests).
# The script never fails: a failing dpkg hook makes every apt run report an
# error.

root="${1%/}"
share="$root/usr/local/share/upstream/firefox"
[ -r "$share/autoconfig.js" ] && [ -r "$share/winland.cfg" ] || exit 0

for dir in "$root"/usr/lib/firefox "$root"/usr/lib/firefox-*; do
    [ -d "$dir" ] || continue
    [ -e "$dir/application.ini" ] || [ -e "$dir/libxul.so" ] || [ -e "$dir/firefox-bin" ] || continue
    mkdir -p "$dir/defaults/pref" 2>/dev/null || continue
    cmp -s "$share/autoconfig.js" "$dir/defaults/pref/autoconfig.js" 2>/dev/null ||
        cp "$share/autoconfig.js" "$dir/defaults/pref/autoconfig.js" 2>/dev/null
    cmp -s "$share/winland.cfg" "$dir/winland.cfg" 2>/dev/null ||
        cp "$share/winland.cfg" "$dir/winland.cfg" 2>/dev/null
done
exit 0
