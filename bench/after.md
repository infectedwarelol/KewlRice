# after

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] |
|:---|---:|
| `rust/target/release/lock-info weather` | 1.6 ± 0.2 |
| `rust/target/release/lock-info forecast 0` | 1.5 ± 0.1 |
| `rust/target/release/lock-info system` | 1.5 ± 0.2 |
| `rust/target/release/lock-info calendar` | 1.0 ± 0.0 |
| `rust/target/release/lock-info stat memory` | 1.0 ± 0.1 |
| `rust/target/release/lock-info stat temp` | 1.1 ± 0.1 |
| `rust/target/release/lock-info greeting` | 1.0 ± 0.0 |
| `rust/target/release/lock-info tip` | 1.0 ± 0.1 |
| `rust/target/release/waybar-weather` | 1.4 ± 0.1 |
| `rust/target/release/waybar-weather icon` | 1.4 ± 0.1 |
| `rust/target/release/window-switcher --list` | 1.2 ± 0.1 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch --list` | 3.4 ± 0.3 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch abyss` | 147.4 ± 37.0 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache rust/target/release/snap-layouts` | 4.5 ± 0.5 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache KEWL_CLIPBOARD_DB=/run/user/1000/kewlrice-bench/clipboard.db rust/target/release/clipboard-menu` | 9.9 ± 0.4 |

Baseline peak RSS of /bin/true under peak-rss: 2284 KB

| Command | Peak RSS (KB) |
|:---|---:|
| `rust/target/release/lock-info weather` | 2764 |
| `rust/target/release/lock-info forecast 0` | 2888 |
| `rust/target/release/lock-info system` | 2656 |
| `rust/target/release/lock-info calendar` | 2676 |
| `rust/target/release/lock-info stat memory` | 2640 |
| `rust/target/release/lock-info stat temp` | 2632 |
| `rust/target/release/lock-info greeting` | 2560 |
| `rust/target/release/lock-info tip` | 2680 |
| `rust/target/release/waybar-weather` | 2696 |
| `rust/target/release/waybar-weather icon` | 2736 |
| `rust/target/release/window-switcher --list` | 2368 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch --list` | 5060 |
| `env -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE XDG_CONFIG_HOME=/run/user/1000/kewlrice-bench/config XDG_STATE_HOME=/run/user/1000/kewlrice-bench/state rust/target/release/theme-switch abyss` | 19168 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache rust/target/release/snap-layouts` | 5820 |
| `env PATH=/run/user/1000/kewlrice-bench/bin:/home/jules/.cargo/bin:/home/jules/.local/bin:/home/jules/.npm-global/bin:/opt/rocm/bin:/usr/local/sbin:/usr/local/bin:/usr/bin:/var/lib/flatpak/exports/bin:/usr/lib/jvm/default/bin:/usr/bin/site_perl:/usr/bin/vendor_perl:/usr/bin/core_perl:/usr/lib/rustup/bin:/home/jules/.cargo/bin:/home/jules/.claude/plugins/cache/headroom-marketplace/headroom/0.42.0/bin XDG_CACHE_HOME=/run/user/1000/kewlrice-bench/cache KEWL_CLIPBOARD_DB=/run/user/1000/kewlrice-bench/clipboard.db rust/target/release/clipboard-menu` | 7276 |
