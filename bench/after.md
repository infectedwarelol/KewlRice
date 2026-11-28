# after

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] |
|:---|---:|
| `rust/target/release/lock-info weather` | 1.4 ± 0.0 |
| `rust/target/release/lock-info forecast 0` | 1.4 ± 0.1 |
| `rust/target/release/lock-info system` | 1.4 ± 0.0 |
| `rust/target/release/lock-info calendar` | 1.0 ± 0.1 |
| `rust/target/release/lock-info stat memory` | 1.0 ± 0.0 |
| `rust/target/release/lock-info stat temp` | 1.0 ± 0.1 |
| `rust/target/release/lock-info greeting` | 0.9 ± 0.1 |
| `rust/target/release/lock-info tip` | 1.0 ± 0.1 |
| `rust/target/release/waybar-weather` | 1.4 ± 0.0 |
| `rust/target/release/waybar-weather icon` | 1.5 ± 0.2 |
| `rust/target/release/window-switcher --list` | 1.2 ± 0.1 |

Baseline peak RSS of /bin/true under peak-rss: 2260 KB

| Command | Peak RSS (KB) |
|:---|---:|
| `rust/target/release/lock-info weather` | 2940 |
| `rust/target/release/lock-info forecast 0` | 3016 |
| `rust/target/release/lock-info system` | 2548 |
| `rust/target/release/lock-info calendar` | 2676 |
| `rust/target/release/lock-info stat memory` | 2524 |
| `rust/target/release/lock-info stat temp` | 2512 |
| `rust/target/release/lock-info greeting` | 2632 |
| `rust/target/release/lock-info tip` | 2528 |
| `rust/target/release/waybar-weather` | 2556 |
| `rust/target/release/waybar-weather icon` | 2680 |
| `rust/target/release/window-switcher --list` | 2368 |
