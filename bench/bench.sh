#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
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
    cat "$table"
    rm -f "$table"
    echo
    echo "| Command | Peak RSS (KB) |"
    echo "|:---|---:|"
    for command in "${commands[@]}"; do
        rss=$(python3 -I -c 'import os, subprocess, sys; child = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL); print(os.wait4(child.pid, 0)[2].ru_maxrss)' $command)
        echo "| \`$command\` | $rss |"
    done
} > "$out"
cat "$out"
