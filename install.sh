#!/usr/bin/env bash
set -e

cd "$(dirname "$0")"

sudo pacman -S --needed git base-devel waybar wofi rofi kitty konsole dolphin mako wtype pipewire-audio pavucontrol python otf-font-awesome noto-fonts grim wl-clipboard python-cairo python-gobject gtk-layer-shell hyprlock plasma-integration btop cmatrix fastfetch playerctl curl ttf-jetbrains-mono-nerd cliphist wl-clip-persist rust fish swaybg unzip libayatana-appindicator cava

mkdir -p ~/rice-backup
cp -r ~/.config/hypr ~/.config/waybar ~/.config/wofi ~/.config/rofi ~/.config/kitty ~/.config/mako ~/.config/btop ~/.config/fastfetch ~/rice-backup/ 2>/dev/null || true
cp ~/.bashrc ~/rice-backup/bashrc 2>/dev/null || true
cp -r ~/.config/fish ~/rice-backup/ 2>/dev/null || true

mkdir -p ~/.config/fish ~/.config/kewlrice ~/.config/fastfetch ~/.config/btop ~/.config/hypr ~/.config/waybar ~/.config/wofi ~/.config/rofi ~/.config/kitty ~/.config/mako ~/.local/share/konsole ~/.local/share/applications
cp -r hypr/* ~/.config/hypr/
cp waybar/* ~/.config/waybar/
cp wofi/* ~/.config/wofi/
cp rofi/* ~/.config/rofi/
cp kitty/* ~/.config/kitty/
cp mako/* ~/.config/mako/
cp btop/* ~/.config/btop/
cp fastfetch/* ~/.config/fastfetch/
cp fish/config.fish ~/.config/fish/config.fish
chsh -s /usr/bin/fish
cp konsole/Transparent.colorscheme konsole/Transparent.profile ~/.local/share/konsole/
cp konsole/konsolerc dolphin/dolphinrc ~/.config/
cp applications/*.desktop ~/.local/share/applications/
cp -r themes templates ~/.config/kewlrice/
cp -r hypr/sounds ~/.config/kewlrice/sounds
mkdir -p ~/.config/hypr/wallpapers
cp wallpapers/* ~/.config/hypr/wallpapers/

cargo build --release --manifest-path rust/Cargo.toml
install -m 755 rust/target/release/kewl-hypr ~/.config/hypr/window-switcher/kewl-hypr
install -m 755 rust/target/release/window-switcher ~/.config/hypr/window-switcher/window-switcher
install -m 755 rust/target/release/ui-daemon ~/.config/hypr/window-switcher/ui-daemon
install -m 755 rust/target/release/waybar-workspaces ~/.config/waybar/workspaces
install -m 755 rust/target/release/popup-request ~/.config/hypr/popups/popup-request
install -m 755 rust/target/release/popups ~/.config/hypr/popups/popups
install -m 755 rust/target/release/control-center ~/.config/hypr/control-center/control-center
install -m 755 rust/target/release/theme-transition ~/.config/hypr/theme-switch/theme-transition
install -m 755 rust/target/release/theme-picker ~/.config/hypr/theme-switch/theme-picker
install -m 755 rust/target/release/snipping-tool ~/.config/hypr/snipping-tool/snipping-tool
install -m 755 rust/target/release/window-frame ~/.config/hypr/window-frame/window-frame
install -m 755 rust/target/release/lock-info ~/.config/hypr/lock/lock-info
install -m 755 rust/target/release/waybar-weather ~/.config/waybar/weather
install -m 755 rust/target/release/theme-switch ~/.config/hypr/theme-switch/theme-switch
install -m 755 rust/target/release/snap-layouts ~/.config/hypr/snap-layouts/snap-layouts
install -m 755 rust/target/release/clipboard-menu ~/.config/hypr/clipboard/clipboard-menu
install -m 755 rust/target/release/brave-video ~/.config/hypr/brave-video/brave-video
install -m 755 rust/target/release/spinning-logo ~/.config/fastfetch/spinning-logo
install -m 755 rust/target/release/globe-builder ~/.config/hypr/window-switcher/globe-builder
install -m 755 rust/target/release/visualizer ~/.config/waybar/visualizer
install -m 755 rust/target/release/spotify-tray ~/.config/hypr/spotify-tray/spotify-tray
install -m 755 rust/target/release/power-menu ~/.config/hypr/power-menu/power-menu
install -m 755 rust/target/release/rice-settings ~/.config/hypr/rice-settings/rice-settings
install -m 644 rust/target/release/libglobe_render.so ~/.config/hypr/window-switcher/libglobe_render.so

chmod +x ~/.config/hypr/window-switcher/window_switcher.py ~/.config/hypr/window-switcher/ui_daemon.py




chmod +x ~/.config/waybar/memory.sh ~/.config/waybar/now-playing.sh ~/.config/waybar/album-art.sh
chmod +x ~/.config/hypr/popups/popups.py

make -C ~/.config/hypr/window-grab install || echo "window-grab plugin build failed (needs hyprland headers)"

chmod +x ~/.config/hypr/launcher.sh ~/.config/hypr/terminal-key-repeat.sh
chmod +x ~/.config/hypr/theme-switch/theme_switch.py ~/.config/hypr/lock/*.sh
~/.config/hypr/theme-switch/theme-switch default

git clone --depth 1 https://github.com/vinceliuice/WhiteSur-icon-theme.git /tmp/WhiteSur-icon-theme
/tmp/WhiteSur-icon-theme/install.sh -d ~/.local/share/icons
rm -rf /tmp/WhiteSur-icon-theme

mkdir -p ~/.cache/kewlrice/geodata
curl -Lo ~/.cache/kewlrice/geodata/ne_50m_land.geojson https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_50m_land.geojson
curl -Lo ~/.cache/kewlrice/geodata/ne_50m_populated_places_simple.geojson https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_50m_populated_places_simple.geojson

sudo cp -r sddm/kewlrice /usr/share/sddm/themes/
sudo install -d -m 755 -o "$USER" -g "$USER" /var/lib/kewlrice-sddm
printf '[Theme]\nCurrent=kewlrice\n' | sudo tee /etc/sddm.conf.d/30-kewlrice.conf
~/.config/hypr/theme-switch/theme-switch "$(cat ~/.local/state/kewlrice/current-theme 2>/dev/null || echo default)"

plasma-apply-colorscheme BreezeDark

echo "Done. Log out and log back in for everything to take effect."
