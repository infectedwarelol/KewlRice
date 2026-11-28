#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --quiet --manifest-path rust/Cargo.toml
mode=${1:?usage: bench/bench.sh before|after}
export PATH="$HOME/.cargo/bin:$PATH"
if [ "$mode" = before ]; then
    lock="python3 hypr/lock/lock_info.py"
    weather="python3 waybar/weather.py"
    switcher="python3 hypr/window-switcher/window_switcher.py"
else
    lock="rust/target/release/lock-info"
    weather="rust/target/release/waybar-weather"
    switcher="rust/target/release/window-switcher"
fi
commands=(
    "$lock weather" "$lock forecast 0" "$lock system" "$lock calendar"
    "$lock stat memory" "$lock stat temp" "$lock greeting" "$lock tip"
    "$weather" "$weather icon" "$switcher --list"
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
        rss=$(rust/target/release/peak-rss $command)
        echo "| \`$command\` | $rss |"
    done
} > "$out"
cat "$out"
