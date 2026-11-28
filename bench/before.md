# before

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 44.8 ± 1.0 |
| `python3 hypr/lock/lock_info.py forecast 0` | 45.5 ± 1.7 |
| `python3 hypr/lock/lock_info.py system` | 60.0 ± 1.9 |
| `python3 hypr/lock/lock_info.py calendar` | 45.8 ± 1.4 |
| `python3 hypr/lock/lock_info.py stat memory` | 46.0 ± 1.7 |
| `python3 hypr/lock/lock_info.py stat temp` | 46.3 ± 1.6 |
| `python3 hypr/lock/lock_info.py greeting` | 45.8 ± 1.2 |
| `python3 hypr/lock/lock_info.py tip` | 45.9 ± 1.5 |
| `python3 waybar/weather.py` | 43.3 ± 1.4 |
| `python3 waybar/weather.py icon` | 43.4 ± 1.8 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 44.0 ± 1.7 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py --list` | 51.0 ± 1.6 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py abyss` | 201.8 ± 43.6 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache python3 hypr/snap-layouts/snap_layouts.py` | 60.0 ± 1.3 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache KEWL_CLIPBOARD_DB=/run/user/1000/kewlrice-bench/clipboard.db python3 hypr/clipboard/clipboard_menu.py` | 43.4 ± 1.4 |

Baseline peak RSS of /bin/true under peak-rss: 2156 KB

| Command | Peak RSS (KB) |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 16712 |
| `python3 hypr/lock/lock_info.py forecast 0` | 16876 |
| `python3 hypr/lock/lock_info.py system` | 20148 |
| `python3 hypr/lock/lock_info.py calendar` | 16752 |
| `python3 hypr/lock/lock_info.py stat memory` | 16752 |
| `python3 hypr/lock/lock_info.py stat temp` | 16752 |
| `python3 hypr/lock/lock_info.py greeting` | 16624 |
| `python3 hypr/lock/lock_info.py tip` | 16752 |
| `python3 waybar/weather.py` | 15940 |
| `python3 waybar/weather.py icon` | 15940 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 15860 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py --list` | 17896 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state python3 hypr/theme-switch/theme_switch.py abyss` | 22076 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache python3 hypr/snap-layouts/snap_layouts.py` | 17124 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache KEWL_CLIPBOARD_DB=/run/user/1000/kewlrice-bench/clipboard.db python3 hypr/clipboard/clipboard_menu.py` | 15120 |
