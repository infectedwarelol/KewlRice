#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --quiet --manifest-path rust/Cargo.toml
mode=${1:?usage: bench/bench.sh before|after}
export PATH="$HOME/.cargo/bin:$PATH"
sandbox="${XDG_RUNTIME_DIR:-/tmp}/kewlrice-bench"
rm -rf "$sandbox"
mkdir -p "$sandbox/config/kewlrice" "$sandbox/config/hypr" "$sandbox/state"
cp -r themes templates "$sandbox/config/kewlrice/"
cp -r hypr/icons hypr/sounds "$sandbox/config/hypr/"
mkdir -p "$sandbox/bin"
printf '#!/bin/sh\ncat >/dev/null\nexit 1\n' > "$sandbox/bin/rofi"
chmod +x "$sandbox/bin/rofi"
for entry in "hello world" "  spaced	text  with   gaps " "a longer clipboard entry that keeps going well past the ninety character preview limit of the menu"; do
    printf '%s' "$entry" | cliphist -db-path "$sandbox/clipboard.db" store
done
cliphist -db-path "$sandbox/clipboard.db" store < screenshots/launcher.png
mkdir -p "$sandbox/globe-cache/kewlrice"
ln -s "${XDG_CACHE_HOME:-$HOME/.cache}/kewlrice/geodata" "$sandbox/globe-cache/kewlrice/geodata"
theme=$(cat "${XDG_STATE_HOME:-$HOME/.local/state}/kewlrice/current-theme" 2>/dev/null || echo default)
isolated="env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=$sandbox/config XDG_STATE_HOME=$sandbox/state"
if [ "$mode" = before ]; then
    lock="python3 hypr/lock/lock_info.py"
    weather="python3 waybar/weather.py"
    switcher="python3 hypr/window-switcher/window_switcher.py"
    themes="python3 hypr/theme-switch/theme_switch.py"
    snap="python3 hypr/snap-layouts/snap_layouts.py"
    clipboard="python3 hypr/clipboard/clipboard_menu.py"
    globe="python3 hypr/window-switcher/globe_builder.py"
else
    lock="rust/target/release/lock-info"
    weather="rust/target/release/waybar-weather"
    switcher="rust/target/release/window-switcher"
    themes="rust/target/release/theme-switch"
    snap="rust/target/release/snap-layouts"
    clipboard="rust/target/release/clipboard-menu"
    globe="rust/target/release/globe-builder"
fi
commands=(
    "$lock weather" "$lock forecast 0" "$lock system" "$lock calendar"
    "$lock stat memory" "$lock stat temp" "$lock greeting" "$lock tip"
    "$weather" "$weather icon" "$switcher --list"
    "$isolated $themes --list" "$isolated $themes $theme"
    "env PATH=$sandbox/bin:$PATH XDG_CACHE_HOME=$sandbox/cache $snap"
    "env PATH=$sandbox/bin:$PATH XDG_CACHE_HOME=$sandbox/cache KEWL_CLIPBOARD_DB=$sandbox/clipboard.db $clipboard"
    "env XDG_CACHE_HOME=$sandbox/globe-cache sh -c 'rm -rf \"\$XDG_CACHE_HOME/kewlrice/globe\"; exec \"\$0\" \"\$@\"' $globe"
)
out="bench/$mode.md"
{
    echo "# $mode"
    echo
    echo "$(uname -r), $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs), $(date -I)"
    echo
    table=$(mktemp)
    hyperfine -N --warmup 3 --runs 20 --export-markdown "$table" "${commands[@]}" >/dev/null 2>&1
    awk -F'|' 'NF > 3 { print "|" $2 "|" $3 "|" }' "$table"
    rm -f "$table"
    echo
    echo "Baseline peak RSS of /bin/true under peak-rss: $(rust/target/release/peak-rss /bin/true) KB"
    echo
    echo "| Command | Peak RSS (KB) |"
    echo "|:---|---:|"
    for command in "${commands[@]}"; do
        rss=$(eval "rust/target/release/peak-rss $command")
        echo "| \`$command\` | $rss |"
    done
} > "$out"
sed -i "s|$PATH|\$PATH|g" "$out"
cat "$out"
