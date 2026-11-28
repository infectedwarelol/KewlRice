# after

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] |
|:---|---:|
| `rust/target/release/lock-info weather` | 1.4 ± 0.1 |
| `rust/target/release/lock-info forecast 0` | 1.4 ± 0.1 |
| `rust/target/release/lock-info system` | 1.4 ± 0.1 |
| `rust/target/release/lock-info calendar` | 0.9 ± 0.0 |
| `rust/target/release/lock-info stat memory` | 1.0 ± 0.0 |
| `rust/target/release/lock-info stat temp` | 1.0 ± 0.1 |
| `rust/target/release/lock-info greeting` | 1.0 ± 0.0 |
| `rust/target/release/lock-info tip` | 1.0 ± 0.1 |
| `rust/target/release/waybar-weather` | 1.4 ± 0.0 |
| `rust/target/release/waybar-weather icon` | 1.4 ± 0.0 |
| `rust/target/release/window-switcher --list` | 1.1 ± 0.1 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch --list` | 3.2 ± 0.1 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch abyss` | 133.0 ± 20.1 |

Baseline peak RSS of /bin/true under peak-rss: 2088 KB

| Command | Peak RSS (KB) |
|:---|---:|
| `rust/target/release/lock-info weather` | 2904 |
| `rust/target/release/lock-info forecast 0` | 2904 |
| `rust/target/release/lock-info system` | 2536 |
| `rust/target/release/lock-info calendar` | 2632 |
| `rust/target/release/lock-info stat memory` | 2656 |
| `rust/target/release/lock-info stat temp` | 2520 |
| `rust/target/release/lock-info greeting` | 2524 |
| `rust/target/release/lock-info tip` | 2624 |
| `rust/target/release/waybar-weather` | 2704 |
| `rust/target/release/waybar-weather icon` | 2676 |
| `rust/target/release/window-switcher --list` | 2440 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch --list` | 5192 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch abyss` | 19084 |
