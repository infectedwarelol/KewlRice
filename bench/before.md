# before

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 55.0 ± 6.0 |
| `python3 hypr/lock/lock_info.py forecast 0` | 51.5 ± 3.9 |
| `python3 hypr/lock/lock_info.py system` | 60.0 ± 4.0 |
| `python3 hypr/lock/lock_info.py calendar` | 44.0 ± 2.6 |
| `python3 hypr/lock/lock_info.py stat memory` | 43.0 ± 1.0 |
| `python3 hypr/lock/lock_info.py stat temp` | 44.0 ± 2.2 |
| `python3 hypr/lock/lock_info.py greeting` | 48.4 ± 4.6 |
| `python3 hypr/lock/lock_info.py tip` | 44.2 ± 2.4 |
| `python3 waybar/weather.py` | 42.0 ± 1.6 |
| `python3 waybar/weather.py icon` | 41.8 ± 1.4 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 44.8 ± 2.3 |

Baseline peak RSS of /bin/true under peak-rss: 2156 KB

| Command | Peak RSS (KB) |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 16752 |
| `python3 hypr/lock/lock_info.py forecast 0` | 16892 |
| `python3 hypr/lock/lock_info.py system` | 20300 |
| `python3 hypr/lock/lock_info.py calendar` | 16740 |
| `python3 hypr/lock/lock_info.py stat memory` | 16732 |
| `python3 hypr/lock/lock_info.py stat temp` | 16732 |
| `python3 hypr/lock/lock_info.py greeting` | 16756 |
| `python3 hypr/lock/lock_info.py tip` | 16748 |
| `python3 waybar/weather.py` | 15960 |
| `python3 waybar/weather.py icon` | 15940 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 15988 |
