# KewlRice

Created by [@infectedwarelol](https://github.com/infectedwarelol).

![The KewlRice desktop with three terminals in their themed frames](screenshots/desktop.png)

KewlRice is a see-through Hyprland rice for Arch Linux. Everything sits on a soft blur, 18 themes recolor the whole desktop (each with its own wallpaper, sounds and terminal frame), little sounds play when apps open and close, and Alt+Tab shows your open apps sitting on a spinning planet. The helpers behind it are written in Rust, so the bar, the lock screen and the menus react without waiting on Python to start.

| Terminal | Alt+Tab | Switching themes |
| --- | --- | --- |
| ![Terminal opening with the spinning Arch logo](screenshots/terminal-spin.gif) | ![Alt+Tab spinning the globe of open apps](screenshots/alttab.gif) | ![The screen sweeping over to a new theme](screenshots/theme-switch.gif) |

## Install

Clone the repo, then run the installer as your normal user. It asks for sudo when it needs it.

```bash
git clone https://github.com/infectedwarelol/KewlRice.git ~/KewlRice
~/KewlRice/install.sh
```

The installer:

- installs Hyprland's companions (Waybar, wofi, rofi, kitty, mako, hyprlock, cava, cliphist and friends), the fonts and Rust
- backs up your current configs to `~/rice-backup`
- copies the configs, themes, sounds and wallpapers into `~/.config`
- builds the Rust helpers in `rust/` and installs them next to the configs
- installs the WhiteSur icons for the Mac style app icons in Alt+Tab
- downloads the Natural Earth map data for the Alt+Tab globe
- installs the themed SDDM login screen and applies the `default` theme

You need Arch or a derivative with Hyprland 0.56 or newer, since the config uses the new Lua config file. Built and tested on an i5-6500 with Hyprland 0.57.

Log out and back in when it finishes.

## Use

| Shortcut | Action |
| --- | --- |
| Super+Q | Terminal |
| Super+R | App launcher, press again to close |
| Super+E | File manager |
| Super+C or Alt+F4 | Close the window |
| Super+F or F11 | Fullscreen on and off |
| Alt+Tab | Spin the planet of open apps, hold Alt and tap Tab to pick one |
| Super+D | Show the desktop, press again to bring your windows back |
| Super+A | Show all open apps at once |
| Super+Z | Snap layouts, pick a layout and which app goes where |
| Super+Shift+S | Snip, then draw on it, blur it or crop it |
| Super+N / Super+Shift+N | Hide the window / show hidden windows |
| Super+V | Clipboard history |
| Super+Shift+V | Make the window float |
| Super+1 to 0 | Go to a workspace |
| Super+Shift+1 to 0 | Move the window to a workspace |
| Super+Tab | Pick a theme |
| Super+I | Rice settings |
| Super+L | Lock the screen |
| Super+Esc | Power menu |
| Super+M | Log out of Hyprland |

The keyboard is French. To change it, open `~/.config/hypr/hyprland.lua`, find `kb_layout = "fr"` and change `fr` to your layout, for example `us`.

## What it does

- **Bar.** A floating Waybar of rounded pills in your theme's colors: the Arch logo, rice settings, volume and media buttons, a now playing pill with a live visualizer and a spinning album disc, the time, date and weather, the tray, network, CPU, RAM, temperature, headset battery and power. Click the song for a bigger player, click the time for a calendar.
- **Themes.** 18 themes on Super+Tab. Each one recolors the borders, bar, launcher, Alt+Tab, clipboard, terminal, prompt, notifications, snipping tool and GTK apps, swaps the wallpaper and the sounds, and draws its own frame around terminals (neon, gothic, frost, sci-fi, vines, constellations, celtic, flames, art deco, synthwave, retro, ribbons and an ornate one). The screen sweeps over to the new look with a soft chime.
- **Alt+Tab.** Your open apps sit on a glowing Earth in your theme's colors, with real coastlines, relief, clouds, shiny oceans and city lights at night, floating in a starfield. The sun follows the real time of day.
- **Glass.** Every app is see-through at 80% over a blur. Brave turns solid on YouTube or while a video plays, Discord turns solid while you watch something in it, and Steam games stay solid.
- **Sounds.** A sound when apps open, close or go fullscreen, on login, when the terminal opens, and a click for every key you type in it.
- **Terminal.** Kitty in your theme's colors with fastfetch and a spinning Arch logo, and the fish shell with a pill prompt.
- **Lock screen, power menu and control center.** A blurred lock screen with a clock, weather, forecast, system stats and the song that's playing. A power menu that asks twice before restarting or shutting down. A control center for volume, microphone, network, do not disturb and media.
- **Snipping tool.** Like on Windows, with drawing, blur and crop.
- **Login screen.** A themed SDDM screen that follows the theme you used last.

## Rust

The helpers that run all the time or on every keypress are Rust binaries in `rust/`. `install.sh` builds them with `cargo build --release` and copies them next to the configs, under the same names the configs call.

| Binary | Does |
| --- | --- |
| `lock-info` | Every text block on the lock screen: weather, forecast, system, calendar, stats, greeting, media, tips |
| `waybar-weather` | The weather pill in the bar |
| `waybar-workspaces` | The workspace dots in the bar, straight from Hyprland's event socket |
| `window-switcher` | The Alt+Tab key handler |
| `kewl-hypr` | Lists and focuses windows for Alt+Tab |
| `theme-switch` | Applies a theme: renders every template, recolors the icons, swaps the wallpaper, sounds and login screen |
| `snap-layouts` | Super+Z |
| `clipboard-menu` | Super+V, with image thumbnails |
| `brave-video` | Turns Brave and Discord solid while a video plays |
| `spinning-logo` | The spinning fastfetch logo in new terminals |
| `globe-builder` | Bakes the Alt+Tab planet textures for each theme |
| `libglobe_render.so` | Draws the planet live, with an AVX2 path |
| `visualizer` | The music visualizer and album disc in the bar |
| `spotify-tray` | The Spotify tray icon |
| `power-menu` | Super+Esc |
| `popup-request` | Opens the calendar and player popups from the bar |

Every Rust helper prints the same output, and writes the same files, as the Python script it replaced. Each one was checked with a diff against the Python output before the configs switched over to it. The planet view, the theme picker, the popups, the control center, the snipping tool, the window frames and rice settings still run in Python on GTK 3. Their Rust ports are in progress.

If you change anything under `rust/`, rebuild and run the installer again:

```bash
cargo build --release --manifest-path ~/KewlRice/rust/Cargo.toml
~/KewlRice/install.sh
```

## Make it yours

| What | Where |
| --- | --- |
| How see-through apps are | `opacity=` in your theme's `palette` (default `0.8`) |
| Blur strength | `size` in the `blur` part of `hyprland.lua` |
| Weather city | `~/.config/hypr/lock/weather-location` |
| Apps that stay solid | the `negative:` list next to the `opacity` rule in `hyprland.lua` |
| App, login, terminal and key sounds | `~/.config/hypr/sounds/` |
| Which color goes where in each app | `templates/` |
| A new theme | a folder in `~/.config/kewlrice/themes/` with a `palette` and a `wallpaper.png` |

A theme's `palette` has one `name=#rrggbb` per line. Copy `themes/burgundy/palette` and change the colors. It needs `background`, `foreground`, `surface`, `primary`, `secondary`, `accent`, `urgent`, `border_active`, `border_inactive` and `color0` through `color15`. You can also set `style=` for the terminal frame, `terminal_padding=`, `blur=off`, `opacity=` and `logo=`, and add a `sounds` folder with any of the files from `hypr/sounds`. The new theme shows up in Super+Tab right away.

You can switch themes from a terminal too:

```bash
~/.config/hypr/theme-switch/theme-switch burgundy
```

## Performance

- The bar, the lock screen and Alt+Tab ask Hyprland directly over its socket instead of starting `hyprctl`.
- Every pill and lock screen block is a native binary that starts in about a millisecond, instead of a Python interpreter that takes 40 to 60.
- The Alt+Tab planet is drawn by a Rust library with an AVX2 path, and its textures are baked once per theme and cached.

### Python vs Rust

`bench/bench.sh` times every helper before and after the rewrite with hyperfine (3 warmup runs, 20 runs each), and measures peak memory with a small `peak-rss` tool. It runs the theme switch and clipboard menu in a throwaway config folder, with `rofi` stubbed out, so it never touches your real setup. Measured on an i5-6500, Linux 7.3.5:

| Task | Python | Rust | Faster | Peak memory |
| --- | --- | --- | --- | --- |
| Lock screen weather | 44.8 ms | 1.6 ms | 28.0x | 16.7 → 2.8 MB |
| Lock screen forecast | 45.5 ms | 1.5 ms | 30.3x | 16.9 → 2.9 MB |
| Lock screen system info | 60.0 ms | 1.5 ms | 40.0x | 20.1 → 2.7 MB |
| Lock screen calendar | 45.8 ms | 1.0 ms | 45.8x | 16.8 → 2.7 MB |
| Lock screen memory stat | 46.0 ms | 1.0 ms | 46.0x | 16.8 → 2.6 MB |
| Lock screen temperature | 46.3 ms | 1.1 ms | 42.1x | 16.8 → 2.6 MB |
| Lock screen greeting | 45.8 ms | 1.0 ms | 45.8x | 16.6 → 2.6 MB |
| Lock screen tip | 45.9 ms | 1.0 ms | 45.9x | 16.8 → 2.7 MB |
| Bar weather | 43.3 ms | 1.4 ms | 30.9x | 15.9 → 2.7 MB |
| Bar weather icon | 43.4 ms | 1.4 ms | 31.0x | 15.9 → 2.7 MB |
| Alt+Tab window list | 44.0 ms | 1.2 ms | 36.7x | 15.9 → 2.4 MB |
| List themes | 51.0 ms | 3.4 ms | 15.0x | 17.9 → 5.1 MB |
| Apply a theme | 201.8 ms | 147.4 ms | 1.4x | 22.1 → 19.2 MB |
| Snap layouts menu | 60.0 ms | 4.5 ms | 13.3x | 17.1 → 5.8 MB |
| Clipboard menu | 43.4 ms | 9.9 ms | 4.4x | 15.1 → 7.3 MB |
| Bake a planet (10 runs) | 2.379 s | 1.634 s | 1.5x | 150.5 → 130.1 MB |

Applying a theme is still about 147 ms, because most of that time goes to `rsvg-convert` drawing the themed icons. The memory column includes about 2.2 MB that the measuring tool itself uses.

The helpers that keep running in the background, measured live:

| Daemon | Python | Rust |
| --- | --- | --- |
| Brave and Discord video watcher | 16.8 MB | 2.8 MB |
| Bar visualizer, idle | 48.0 MB, 46 CPU ticks per 10 s | 16.1 MB, 2 CPU ticks per 10 s |
| Spotify tray | 62.2 MB | 33.9 MB |

The raw numbers are in `bench/before.md` and `bench/after.md`. To run it yourself, from a Hyprland session:

```bash
~/KewlRice/bench/bench.sh before
~/KewlRice/bench/bench.sh after
```

## Uninstall

The installer copies your old configs to `~/rice-backup` before it replaces them. To go back, copy them back into `~/.config`:

```bash
cp -r ~/rice-backup/* ~/.config/
```

This does not remove packages, the WhiteSur icons or the SDDM theme. Remove those yourself if you don't want them.

## If something looks off

- **The weather says "Weather unavailable".** The weather comes from wttr.in, so check that `curl https://wttr.in` works on your network.
- **Alt+Tab shows a plain sphere.** The planet for that theme is still being baked, or the map data is missing from `~/.cache/kewlrice/geodata`. Run `~/.config/hypr/window-switcher/globe-builder` to see why.
- **A pill or shortcut does nothing.** A Rust helper is missing. Rebuild it with the `cargo build` command above and run the installer again.
- **A change does not show up.** Log out and back in.

## Credits

Built on [Hyprland](https://hyprland.org), [Waybar](https://github.com/Alexays/Waybar), [rofi](https://github.com/davatorium/rofi), [kitty](https://sw.kovidgoyal.net/kitty), [cava](https://github.com/karlstav/cava), [cliphist](https://github.com/sentriz/cliphist), [gtk-layer-shell](https://github.com/wmww/gtk-layer-shell), the [WhiteSur icons](https://github.com/vinceliuice/WhiteSur-icon-theme) by vinceliuice, [Heroicons](https://heroicons.com) and [fastfetch](https://github.com/fastfetch-cli/fastfetch). Map data from [Natural Earth](https://www.naturalearthdata.com). Weather by [wttr.in](https://wttr.in).
