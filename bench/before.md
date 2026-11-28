# before

7.3.5-arch1-1, Intel(R) Core(TM) i5-6500 CPU @ 3.20GHz, 2026-11-28

| Command | Mean Wall Time [ms] | Change | Factor |
|:---|---:|---:|:---|
| `python3 hypr/lock/lock_info.py weather` | 43.9 ± 1.4 |  |  |
| `python3 hypr/lock/lock_info.py forecast 0` | 43.6 ± 1.3 | -0.6% |  |
| `python3 hypr/lock/lock_info.py system` | 57.2 ± 1.0 | +30.3% | (1.3x slower) |
| `python3 hypr/lock/lock_info.py calendar` | 43.2 ± 1.2 | -1.5% |  |
| `python3 hypr/lock/lock_info.py stat memory` | 43.3 ± 1.5 | -1.4% |  |
| `python3 hypr/lock/lock_info.py stat temp` | 43.4 ± 0.9 | -1.1% |  |
| `python3 hypr/lock/lock_info.py greeting` | 43.0 ± 1.2 | -2.0% |  |
| `python3 hypr/lock/lock_info.py tip` | 43.0 ± 1.1 | -2.0% |  |
| `python3 waybar/weather.py` | 40.4 ± 1.0 | -7.9% |  |
| `python3 waybar/weather.py icon` | 40.7 ± 1.0 | -7.3% |  |
| `python3 hypr/window-switcher/window_switcher.py --list` | 42.7 ± 1.0 | -2.6% |  |

| Command | Peak RSS (KB) |
|:---|---:|
| `python3 hypr/lock/lock_info.py weather` | 16752 |
| `python3 hypr/lock/lock_info.py forecast 0` | 16880 |
| `python3 hypr/lock/lock_info.py system` | 20176 |
| `python3 hypr/lock/lock_info.py calendar` | 16732 |
| `python3 hypr/lock/lock_info.py stat memory` | 16752 |
| `python3 hypr/lock/lock_info.py stat temp` | 16752 |
| `python3 hypr/lock/lock_info.py greeting` | 16624 |
| `python3 hypr/lock/lock_info.py tip` | 16644 |
| `python3 waybar/weather.py` | 16084 |
| `python3 waybar/weather.py icon` | 15940 |
| `python3 hypr/window-switcher/window_switcher.py --list` | 15880 |
