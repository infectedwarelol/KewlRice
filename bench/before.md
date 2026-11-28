# before

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 43.3 ± 1.1 |
| `python3 hypr/lock/lock_info.py forecast 0` | 43.3 ± 1.1 |
| `python3 hypr/lock/lock_info.py system` | 57.1 ± 1.2 |
| `python3 hypr/lock/lock_info.py calendar` | 43.1 ± 1.1 |
| `python3 hypr/lock/lock_info.py stat memory` | 43.2 ± 1.1 |
| `python3 hypr/lock/lock_info.py stat temp` | 43.5 ± 1.1 |
| `python3 hypr/lock/lock_info.py greeting` | 43.0 ± 0.8 |
| `python3 hypr/lock/lock_info.py tip` | 43.1 ± 1.2 |
| `python3 waybar/weather.py` | 40.9 ± 1.1 |
| `python3 waybar/weather.py icon` | 40.5 ± 0.8 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 43.3 ± 1.9 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py --list` | 48.6 ± 1.3 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py abyss` | 183.7 ± 8.2 |

Baseline peak RSS of /bin/true under peak-rss: 2284 KB

| Command | Peak RSS (KB) |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 16772 |
| `python3 hypr/lock/lock_info.py forecast 0` | 16800 |
| `python3 hypr/lock/lock_info.py system` | 20048 |
| `python3 hypr/lock/lock_info.py calendar` | 16816 |
| `python3 hypr/lock/lock_info.py stat memory` | 16752 |
| `python3 hypr/lock/lock_info.py stat temp` | 16732 |
| `python3 hypr/lock/lock_info.py greeting` | 16612 |
| `python3 hypr/lock/lock_info.py tip` | 16728 |
| `python3 waybar/weather.py` | 16004 |
| `python3 waybar/weather.py icon` | 16004 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 16052 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py --list` | 17928 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py abyss` | 22260 |
