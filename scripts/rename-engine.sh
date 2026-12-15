#!/usr/bin/env bash
# One-time migration: rename the vendored engine's crate, library and JNI
# package/classes to Winland's names. Kept in the repo to document the mapping.
set -euo pipefail

ENGINE="$(cd "$(dirname "$0")/../engine" && pwd)"
cd "$ENGINE"

# 1) Crate + shared library name -> libwinland_desktop.so
sed -i 's/^name = "localdesktop"$/name = "winland-desktop"/' Cargo.toml
perl -0pi -e 's/\[lib\]\ncrate-type/\[lib\]\nname = "winland_desktop"\ncrate-type/' Cargo.toml

# 2) JNI entry points: Java_app_polarbear_<Class>_ -> Java_com_winland_server_desktop_<WinlandClass>_
map=(
  "PortalActivity WinlandDesktopActivity"
  "SessionControls WinlandSessionControls"
  "CapturePermissions WinlandCapturePermissions"
  "ClipboardWatch WinlandClipboardWatch"
  "SoftKeyboardBridge WinlandSoftKeyboardBridge"
  "KeyboardAccessibilityService WinlandKeyboardAccessibilityService"
  "PortalReport WinlandPortalReport"
  "ComposeOverlay WinlandComposeOverlay"
  "FileTransfers WinlandFileTransfers"
  "GamepadBridge WinlandGamepadBridge"
  "RecoveryScreen WinlandRecoveryScreen"
  "TouchControls WinlandTouchControls"
)
args=()
for pair in "${map[@]}"; do
  old="${pair%% *}"
  new="${pair##* }"
  args+=(-e "s/Java_app_polarbear_${old}_/Java_com_winland_server_desktop_${new}_/g")
done
find src -name '*.rs' -print0 | xargs -0 sed -i "${args[@]}"

# 3) Dotted class names resolved through the Activity class loader.
find src -name '*.rs' -print0 | xargs -0 sed -i \
  -e 's/"app\.polarbear\.PortalReport"/"com.winland.server.desktop.WinlandPortalReport"/g' \
  -e 's/"app\.polarbear\.SoftKeyboardBridge"/"com.winland.server.desktop.WinlandSoftKeyboardBridge"/g' \
  -e 's/"app\.polarbear\.ComposeOverlay"/"com.winland.server.desktop.WinlandComposeOverlay"/g' \
  -e 's/"app\.polarbear\.RecoveryScreen"/"com.winland.server.desktop.WinlandRecoveryScreen"/g' \
  -e 's/app\.polarbear\.RecoveryScreen/com.winland.server.desktop.WinlandRecoveryScreen/g' \
  -e 's/"app\.polarbear"/"com.winland.server.desktop"/g'

# 4) Comments.
sed -i 's/liblocaldesktop\.so/libwinland_desktop.so/g' build.rs src/android/proot/payload.rs

# 5) Drop the vendored engine app sources: the renamed copies live in our app.
rm -rf src/android/kotlin src/android/java src/android/dex

# 6) Fail loudly if any old symbol survived.
if grep -rn 'app\.polarbear\|Java_app_polarbear' src --include=*.rs; then
  echo "ERROR: old Portal symbols remain" >&2
  exit 1
fi

echo "rename complete"
grep -nE '^name|^\[lib\]' Cargo.toml
