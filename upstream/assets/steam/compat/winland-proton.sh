#!/bin/sh
# Managed by Winland: runs Windows games with Valve's Proton for ARM64.
#
# Proton 11 ARM64 is Wine built as ARM64EC with FEX inside it, so Wine,
# DXVK and VKD3D-Proton run natively on Turnip and only the game's own x86
# code is translated. Valve's stock tool wraps Proton in pressure-vessel (a
# bwrap container of Steam Linux Runtime 4); under PRoot every container
# mount and path lookup costs a ptrace stop, so this tool runs the same
# Proton build directly on Winland's Debian guest instead. The stock
# "Proton (ARM64)" stays selectable per game.
#
# Per-game launch options (Properties > General > Launch Options):
#   WINLAND_PROTON=/path/to/proton %command%   use a specific Proton build
#   WINLAND_PROTON=stable %command%            newest stable Proton (ARM64)
#                                             instead of Experimental
#   WINLAND_WOW64=box64 %command%              32-bit games through Box64's
#                                             WoW64 backend instead of FEX
#   WINLAND_VRAM_MB=6144 %command%             video memory games are told
#                                             they have (default 4096)

# Settings from Winland's game panel: this game's own file, else the shared
# one (KEY=value lines). A variable already set, by the game's launch
# options for one, wins.
winland_settings=/usr/local/lib/winland/settings
for winland_conf in "$winland_settings/app-${STEAM_COMPAT_APP_ID:-${SteamAppId:-0}}.conf" "$winland_settings/game.conf"; do
    [ -r "$winland_conf" ] || continue
    while IFS='=' read -r key value; do
        case "$key" in
            WINLAND_*|FEX_*) ;;
            *) continue ;;
        esac
        case "$key" in *[!A-Za-z0-9_]*) continue ;; esac
        eval "[ -n \"\${$key+set}\" ]" || export "$key=$value"
    done < "$winland_conf"
    break
done
unset winland_settings winland_conf key value

verb="$1"
[ "$#" -gt 0 ] && shift

STEAM_ROOT="${STEAM_COMPAT_CLIENT_INSTALL_PATH:-$HOME/.local/share/Steam}"

message() {
    if command -v zenity >/dev/null 2>&1; then
        zenity --error --title="Winland Proton" --width=460 --text="$1" 2>/dev/null
    fi
    echo "winland-proton: $1" >&2
}

# Every Steam library folder, the main one first.
library_folders() {
    echo "$STEAM_ROOT"
    vdf="$STEAM_ROOT/steamapps/libraryfolders.vdf"
    [ -r "$vdf" ] && sed -n 's/^[[:space:]]*"path"[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$vdf"
}

# Proton Experimental (ARM64) carries the newest FEX, DXVK and VKD3D-Proton
# (FEX's JIT disk cache needs FEX-2609 or later; Proton 11.0-2 ships older),
# so it wins when installed (Steam updates it like any other tool).
# Otherwise, or with WINLAND_PROTON=stable, the newest stable one.
find_proton() {
    library_folders | while IFS= read -r library; do
        for proton in "$library"/steamapps/common/Proton*ARM64*/proton \
                      "$library"/steamapps/common/Proton*arm64*/proton; do
            [ -f "$proton" ] || continue
            case "$proton" in
                *Experimental*) [ "$1" = stable ] || echo "1 $proton" ;;
                *) echo "0 $proton" ;;
            esac
        done
    done | sort -uV | tail -n 1 | cut -d' ' -f2-
}

case "$WINLAND_PROTON" in
    ""|experimental) proton=$(find_proton) ;;
    stable) proton=$(find_proton stable) ;;
    *) proton="$WINLAND_PROTON" ;;
esac
if [ -z "$proton" ] || [ ! -f "$proton" ]; then
    case "$WINLAND_PROTON" in
        ""|experimental)
            # Steam does not pull Proton in for a custom tool (only
            # require_tool_appid would, and that wraps it outside us), so
            # open Steam's install dialog for Proton 11.0 (ARM64) ourselves.
            steam steam://install/4628740 >/dev/null 2>&1 &
            message "Proton for ARM64 is not installed yet. Winland opened Steam's install dialog for \"Proton 11.0 (ARM64)\".\n\nInstall it, then start the game again once the download finishes." ;;
        stable)
            message "No stable Proton for ARM64 is installed.\n\nIn Steam, open Library, show Tools, and install \"Proton 11.0 (ARM64)\". Or choose Newest for Proton in Winland's game panel (and drop WINLAND_PROTON=stable from the game's launch options, if it is there)." ;;
        *)
            message "WINLAND_PROTON is set to a Proton that does not exist:\n$WINLAND_PROTON\n\nCorrect or remove it in the game's launch options." ;;
    esac
    exit 1
fi

# Steam's own runtime libraries are for the client, not for Wine.
if [ -n "$LD_LIBRARY_PATH" ]; then
    LD_LIBRARY_PATH=$(printf '%s' "$LD_LIBRARY_PATH" | tr ':' '\n' | grep -v '/steamrtarm64' | paste -sd: -)
    [ -n "$LD_LIBRARY_PATH" ] && export LD_LIBRARY_PATH || unset LD_LIBRARY_PATH
fi

# Steam prepends its overlay to LD_PRELOAD without a separator, which
# swallows Winland's drmshim.so (the GPU render-node shim). Split the glued
# entries and keep only libraries that exist.
repair_preload() {
    preload=$(printf '%s\n' "$LD_PRELOAD" | sed 's#\.so/#.so:/#g' | tr ' :' '\n\n' |
        while IFS= read -r lib; do [ -n "$lib" ] && [ -f "$lib" ] && echo "$lib"; done | paste -sd: -)
    [ -n "$preload" ] && export LD_PRELOAD="$preload" || unset LD_PRELOAD
}
repair_preload

# Wine relocates DLL pages in a private file mapping and then makes them
# executable, which needs SELinux execmod; Android denies it to apps. This
# preload moves such pages to anonymous memory first (winland-execmod.c).
execmod=/usr/local/lib/winland/steam/winland-execmod.so
[ -f "$execmod" ] && export LD_PRELOAD="$execmod${LD_PRELOAD:+:$LD_PRELOAD}"

# Wine's esync fallback needs many descriptors; fsync (futex_waitv) is
# available on Winland's Android kernels and is Proton's default.
ulimit -n "$(ulimit -Hn)" 2>/dev/null

# Turnip reports most of the shared system RAM as device-local memory, so
# DXVK tells games they have ~11 GB of VRAM and they fill it with texture
# caches (Trackmania: 6 GB), which swaps the whole tablet. Report a 4 GB
# GPU instead; a game's own DXVK_CONFIG launch option still wins.
export DXVK_CONFIG="dxgi.maxDeviceMemory = ${WINLAND_VRAM_MB:-4096}; dxgi.maxSharedMemory = ${WINLAND_VRAM_MB:-4096}${DXVK_CONFIG:+; $DXVK_CONFIG}"

# Keep compiled shaders between runs: Mesa's cache for Turnip pipelines and
# FEX's JIT cache for translated x86 code.
export MESA_SHADER_CACHE_MAX_SIZE="${MESA_SHADER_CACHE_MAX_SIZE:-4G}"
export FEX_DISKCACHE="${FEX_DISKCACHE:-1}"

# Frame-rate cap and FPS counter from Winland's game panel (or the
# WINLAND_FPS_LIMIT=N / WINLAND_HUD=1 launch options). A cap already in the
# game's own DXVK_CONFIG wins.
case "${WINLAND_FPS_LIMIT:-0}" in
    ''|0|*[!0-9]*) ;;
    *)
        case "$DXVK_CONFIG" in
            *maxFrameRate*) ;;
            *) export DXVK_CONFIG="$DXVK_CONFIG; dxgi.maxFrameRate = $WINLAND_FPS_LIMIT; d3d9.maxFrameRate = $WINLAND_FPS_LIMIT" ;;
        esac
        export VKD3D_FRAME_RATE="${VKD3D_FRAME_RATE:-$WINLAND_FPS_LIMIT}"
        ;;
esac
[ "$WINLAND_HUD" = 1 ] && export DXVK_HUD="${DXVK_HUD:-fps}"

# Ubisoft Connect's overlay inline-hooks the game's graphics DLLs with x86
# code; Proton ARM64's DXVK/dxgi are ARM64EC, so the hooked entry point
# raises SIGILL and the game reports "Corrupted installation (CODE 011)".
# Keep the overlay and upc's "enable the overlay" prompt (whose default
# answer turns it back on) off in this game's prefix. upc creates its
# settings on first start, after this runs, so seed them for every user as
# soon as the launcher is installed.
# Stopgap until FEX/Wine handle x86 hooks over ARM64EC code.
ubisoft_overlay_off() {
    [ -d "$1/pfx/drive_c/Program Files (x86)/Ubisoft/Ubisoft Game Launcher" ] || return 0
    for appdata in "$1"/pfx/drive_c/users/*/AppData/Local; do
        [ -d "$appdata" ] || continue
        case "$appdata" in */users/Public/*) continue ;; esac
        yaml="$appdata/Ubisoft Game Launcher/settings.yaml"
        if [ -f "$yaml" ]; then
            # upc writes CRLF line endings.
            awk '
                /^[^ ]/ { in_overlay = ($0 ~ /^overlay:\r?$/) }
                in_overlay && $0 ~ /^  (enabled|warning_enabled): true\r?$/ { sub(/true/, "false") }
                { print }
            ' "$yaml" > "$yaml.portal-tmp" && mv "$yaml.portal-tmp" "$yaml"
        else
            mkdir -p "${yaml%/*}" && printf 'overlay:\n  enabled: false\n  warning_enabled: false\n' > "$yaml"
        fi
    done
}
[ -n "$STEAM_COMPAT_DATA_PATH" ] && ubisoft_overlay_off "$STEAM_COMPAT_DATA_PATH"
unset appdata yaml

if [ "$WINLAND_WOW64" = box64 ]; then
    if [ -f /opt/box64/wowbox64.dll ]; then
        export HODLL=wowbox64.dll
        export WINEDLLPATH="/opt/box64${WINEDLLPATH:+:$WINEDLLPATH}"
    else
        echo "winland-proton: Box64 is not installed; using FEX" >&2
    fi
fi

exec "$proton" "$verb" "$@"
