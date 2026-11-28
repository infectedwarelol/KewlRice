#!/usr/bin/env python3
import concurrent.futures
import datetime
import getpass
import json
import math
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import urllib.parse
import urllib.request
from pathlib import Path

import cairo
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_version("GtkLayerShell", "0.1")
gi.require_foreign("cairo")
from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Gtk, GtkLayerShell

try:
    gi.require_version("GLibUnix", "2.0")
    from gi.repository import GLibUnix
    unix_signal_add = GLibUnix.signal_add
except (ValueError, ImportError):
    unix_signal_add = GLib.unix_signal_add

HOME = Path.home()
CONFIG_DIR = Path(os.environ.get("XDG_CONFIG_HOME") or HOME / ".config")
HYPR_DIR = CONFIG_DIR / "hypr"
SETTINGS_DIR = HYPR_DIR / "rice-settings"
SETTINGS_FILE = SETTINGS_DIR / "settings.json"
THEME_SWITCH_DIR = HYPR_DIR / "theme-switch"
THEME_SWITCH = THEME_SWITCH_DIR / "theme_switch.py"
CONTROL_CENTER_DIR = HYPR_DIR / "control-center"
LOCK_SCRIPT = HYPR_DIR / "lock" / "lock.sh"
AVATAR_FILE = HYPR_DIR / "lock" / "avatar.png"
SOUNDS_DIR = HYPR_DIR / "sounds"
HYPRLAND_CONFIG = HYPR_DIR / "hyprland.lua"
HYPRLAND_COLORS = HYPR_DIR / "colors.lua"
HYPRIDLE_CONFIG = HYPR_DIR / "hypridle.conf"
HYPRLOCK_TEMPLATE = CONFIG_DIR / "kewlrice" / "templates" / "hypr" / "hyprlock.conf"
HYPRLOCK_CONFIG = HYPR_DIR / "hyprlock.conf"
WAYBAR_STYLE = CONFIG_DIR / "waybar" / "style.css"
MAKO_CONFIG = CONFIG_DIR / "mako" / "config"
ROFI_CONFIG = CONFIG_DIR / "rofi" / "config.rasi"
FONT_DIR = HOME / ".local" / "share" / "fonts" / "rice-settings"
PID_FILE = Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / "kewl-rice-settings.pid"
KEYBIND_LABEL = "SUPER + I"
WINDOW_WIDTH_RATIO = 0.6
WINDOW_HEIGHT_RATIO = 0.66
WINDOW_MAX_WIDTH = 1180
WINDOW_MAX_HEIGHT = 760
SIDEBAR_WIDTH = 230
PAGE_FADE_MILLISECONDS = 120
MUTED_MIX = 0.45
PANEL_OPACITY = 0.96
GROUP_TINT = 0.07
SECONDARY_ALPHA = 0.68
TEXT_CONTRAST = 4.5
ICON_CONTRAST = 3.2
FADE_MILLISECONDS = 180
SLIDER_DEBOUNCE_MILLISECONDS = 300
ENTRY_DEBOUNCE_MILLISECONDS = 600
STATUS_MILLISECONDS = 2000
COMMAND_TIMEOUT_SECONDS = 10
AVATAR_SAVE_SIZE = 512
FALLBACK_COLORS = {
    "background": "#2c0809", "foreground": "#f3e6e4", "surface": "#460f11",
    "primary": "#800020", "secondary": "#893f45", "accent": "#c06a73", "urgent": "#ffc857",
}

HASH_MARKERS = ("# >>> rice-settings >>>", "# <<< rice-settings <<<")
LUA_MARKERS = ("-- >>> rice-settings >>>", "-- <<< rice-settings <<<")
CSS_MARKERS = ("/* >>> rice-settings >>> */", "/* <<< rice-settings <<< */")
STATE_PATTERN = re.compile(r"rice-settings-state (.*?)(?: \*/)?$", re.MULTILINE)
SESSION_BEGIN = "# rice-settings-session-begin"
SESSION_END = "# rice-settings-session-end"
SESSION_CARD_ANCHOR = "shape {\n    monitor =\n    size = 484, 299\n"
GREETING_ANCHOR = "label {\n    monitor =\n    text = cmd[update:60000] $HOME/.config/hypr/lock/lock_info.py greeting\n"
INPUT_FIELD_ANCHOR = "\ninput-field {\n"
SCREEN_POWER_FUNCTIONS = (
    "function RiceSettingsScreenOff() hl.dispatch(hl.dsp.dpms({ action = \"off\" })) end\n"
    "function RiceSettingsScreenOn() hl.dispatch(hl.dsp.dpms({ action = \"on\" })) end\n"
    "hl.layer_rule({ name = \"rice-settings-glass\", match = { namespace = \"^kewl-rice-settings$\" }, blur = true, ignore_alpha = 0.2, animation = \"popin 94%\" })\n"
)

CLOCK_FONTS = (
    ("Default", "Noto Sans", None),
    ("Bebas Neue", "Bebas Neue", "Bebas Neue"),
    ("Orbitron", "Orbitron", "Orbitron:wght@700"),
    ("Outfit", "Outfit", "Outfit:wght@700"),
    ("Space Grotesk", "Space Grotesk", "Space Grotesk:wght@700"),
    ("Unbounded", "Unbounded", "Unbounded:wght@700"),
    ("Big Shoulders", "Big Shoulders", "Big Shoulders:wght@700"),
)
LOCK_DEFAULTS = {
    "clock_style": "big", "clock_font": "Default", "clock_24h": True, "accent_clock": False,
    "show_date": True, "greeting": True, "profile_picture": True, "password_field": "pill",
    "power_buttons": True, "background_source": "wallpaper", "blur": 0, "brightness": 0.82,
}
IDLE_DEFAULTS = {"lock_after": 5, "screen_off_after": 0, "sleep_after": 15, "lock_before_sleep": True}
IDLE_UNSET = {"lock_after": 0, "screen_off_after": 0, "sleep_after": 0, "lock_before_sleep": True}
MAKO_ANCHORS = (("top-left", "Top left"), ("top-center", "Top center"), ("top-right", "Top right"), ("bottom-right", "Bottom right"))
NAV_ENTRIES = (
    ("home", "Profile", "home"),
    ("waybar", "Waybar", "bars-3"),
    ("hyprland", "Hyprland", "computer-desktop"),
    ("rofi", "Rofi", "magnifying-glass"),
    ("theme", "Theme", "swatch"),
    ("notifications", "Notifications", "bell"),
    ("lock", "Idle & Lockscreen", "lock-closed"),
)
NAV_TITLES = {key: label for key, label, _ in NAV_ENTRIES}
SIDEBAR_GROUPS = (("waybar", "hyprland", "rofi"), ("theme", "notifications", "lock"))
TILE_COLORS = {"waybar": "primary", "hyprland": "secondary", "rofi": "accent", "theme": "accent", "notifications": "primary", "lock": "secondary"}
SIDEBAR_AVATAR_SIZE = 36
SLIDER_WIDTH = 220
TILE_ICON_SIZE = 14
BUTTON_ICON_SIZE = 16
ON_LIGHT_COLOR = "#18181b"

sys.path.insert(0, str(Path.home() / ".config" / "hypr" / "icons"))
from heroicons import icon_pixbuf
sys.path.insert(0, str(CONTROL_CENTER_DIR))
sys.path.insert(0, str(THEME_SWITCH_DIR))
from control_center import load_palette, rgba


class SettingsError(Exception):
    pass


def run_command(command, timeout=COMMAND_TIMEOUT_SECONDS):
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=timeout)
    except FileNotFoundError:
        raise SettingsError(f"{command[0]} is not installed")
    except subprocess.TimeoutExpired:
        raise SettingsError(f"{command[0]} timed out")
    if result.returncode != 0:
        output_lines = (result.stderr or result.stdout).strip().splitlines()
        raise SettingsError(output_lines[-1] if output_lines else f"{command[0]} exited with {result.returncode}")
    return result.stdout


def process_running(name):
    return subprocess.run(["pgrep", "-x", name], capture_output=True).returncode == 0


def read_text(path):
    try:
        return path.read_text()
    except FileNotFoundError:
        return ""
    except (OSError, UnicodeDecodeError) as error:
        raise SettingsError(f"cannot read {path}: {error}")


def backup_before_write(path):
    if not path.exists():
        return
    backup = path.with_name(f"{path.name}.bak-{datetime.date.today().isoformat()}")
    if not backup.exists():
        shutil.copy2(path, backup)


def atomic_write(path, content, backup=True):
    if backup:
        backup_before_write(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(f".{path.name}.rice-settings-tmp")
    try:
        temporary.write_text(content)
        if path.exists():
            shutil.copymode(path, temporary)
        os.replace(temporary, path)
    except OSError as error:
        temporary.unlink(missing_ok=True)
        raise SettingsError(f"cannot write {path}: {error}")


def atomic_write_bytes(path, writer):
    backup_before_write(path)
    temporary = path.with_name(f".{path.name}.rice-settings-tmp")
    try:
        writer(temporary)
        os.replace(temporary, path)
    except (OSError, GLib.Error) as error:
        temporary.unlink(missing_ok=True)
        raise SettingsError(f"cannot write {path}: {error}")


def block_span(text, markers):
    opening, closing = markers
    start = text.find(opening + "\n")
    if start == -1:
        return None
    end = text.find(closing, start)
    if end == -1:
        raise SettingsError(f"rice-settings block is not closed ({opening})")
    end += len(closing)
    if text[end:end + 1] == "\n":
        end += 1
    return start, end


def split_block(text, markers):
    found = block_span(text, markers)
    if not found:
        return text, "", {}
    start, end = found
    block = text[start:end]
    state = {}
    match = STATE_PATTERN.search(block)
    if match:
        try:
            loaded = json.loads(match.group(1))
            if isinstance(loaded, dict):
                state = loaded
        except ValueError:
            state = {}
    return text[:start] + text[end:], block, state


def state_line(prefix, state, suffix=""):
    return f"{prefix} rice-settings-state {json.dumps(state, separators=(', ', ': '))}{suffix}\n"


def append_location(text):
    return len(text), len(text)


def write_block(path, markers, body, locate=append_location):
    text = read_text(path)
    opening, closing = markers
    block = f"{opening}\n{body}{closing}\n"
    found = block_span(text, markers)
    if found:
        start, end = found
    else:
        start, end = locate(text)
        if start == len(text) and text and not text.endswith("\n"):
            block = "\n" + block
    updated = text[:start] + block + text[end:]
    if updated != text:
        atomic_write(path, updated)
        return True
    return False


def integer_setting(text, pattern, fallback):
    match = re.search(pattern, text)
    return int(match.group(1)) if match else fallback


def read_hyprland():
    text, _, overrides = split_block(read_text(HYPRLAND_CONFIG), LUA_MARKERS)
    blur_body = re.search(r"blur\s*=\s*\{([^}]*)\}", text)
    blur_text = blur_body.group(1) if blur_body else ""
    colors = read_text(HYPRLAND_COLORS)
    blur_style = re.search(r'blur\s*=\s*"(\w+)"', colors) or re.search(r'blur\s*=\s*"(\w+)"', text)
    animations = re.search(r"animations\s*=\s*\{\s*enabled\s*=\s*(true|false)", text)
    base = {
        "gaps_in": integer_setting(text, r"\bgaps_in\s*=\s*(\d+)", 5),
        "gaps_out": integer_setting(text, r"\bgaps_out\s*=\s*(\d+)", 20),
        "border_size": integer_setting(text, r"\bborder_size\s*=\s*(\d+)", 2),
        "rounding": integer_setting(text, r"\brounding\s*=\s*(\d+)", 10),
        "blur_enabled": (blur_style.group(1) if blur_style else "on") != "off",
        "blur_size": integer_setting(blur_text, r"\bsize\s*=\s*(\d+)", 8),
        "blur_passes": integer_setting(blur_text, r"\bpasses\s*=\s*(\d+)", 1),
        "animations": (animations.group(1) if animations else "true") == "true",
    }
    return base, {key: value for key, value in overrides.items() if key in base}


def lua_value(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    return str(int(value))


def write_hyprland(overrides):
    general = {key: overrides[key] for key in ("gaps_in", "gaps_out", "border_size") if key in overrides}
    blur = {name: overrides[key] for key, name in (("blur_enabled", "enabled"), ("blur_size", "size"), ("blur_passes", "passes")) if key in overrides}
    sections = []
    if general:
        sections.append("    general = { " + ", ".join(f"{key} = {lua_value(value)}" for key, value in general.items()) + " },")
    if "rounding" in overrides or blur:
        parts = []
        if "rounding" in overrides:
            parts.append(f"rounding = {lua_value(overrides['rounding'])}")
        if blur:
            parts.append("blur = { " + ", ".join(f"{key} = {lua_value(value)}" for key, value in blur.items()) + " }")
        sections.append("    decoration = { " + ", ".join(parts) + " },")
    if "animations" in overrides:
        sections.append(f"    animations = {{ enabled = {lua_value(overrides['animations'])} }},")
    body = state_line("--", overrides) + SCREEN_POWER_FUNCTIONS
    if sections:
        body += "hl.config({\n" + "\n".join(sections) + "\n})\n"
    write_block(HYPRLAND_CONFIG, LUA_MARKERS, body)
    if os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") and shutil.which("hyprctl"):
        run_command(["hyprctl", "reload"])
        errors = subprocess.run(["hyprctl", "configerrors"], capture_output=True, text=True).stdout.strip()
        if errors and errors.lower() != "no errors":
            raise SettingsError(f"Hyprland: {errors.splitlines()[0]}")


def read_waybar():
    text, _, overrides = split_block(read_text(WAYBAR_STYLE), CSS_MARKERS)
    base = {"font_size": integer_setting(text, r"\*\s*\{[^}]*?font-size:\s*(\d+)px", 13)}
    return base, {key: value for key, value in overrides.items() if key in base}


def write_waybar(overrides):
    body = state_line("/*", overrides, " */")
    if "font_size" in overrides:
        body += f"* {{ font-size: {int(overrides['font_size'])}px; }}\n"
    write_block(WAYBAR_STYLE, CSS_MARKERS, body)
    if process_running("waybar"):
        run_command(["pkill", "-USR2", "-x", "waybar"])


def read_rofi():
    text, _, overrides = split_block(read_text(ROFI_CONFIG), CSS_MARKERS)
    font = re.search(r'font:\s*"([^"]+?)\s+(\d+)"', text)
    base = {
        "font_family": font.group(1) if font else "Noto Sans",
        "font_size": int(font.group(2)) if font else 10,
        "width": integer_setting(text, r"window\s*\{[^}]*?width:\s*(\d+)px", 960),
    }
    return base, {key: value for key, value in overrides.items() if key in ("font_size", "width")}


def write_rofi(overrides, font_family):
    body = state_line("/*", overrides, " */")
    if "font_size" in overrides:
        body += f'* {{ font: "{font_family} {int(overrides["font_size"])}"; }}\n'
    if "width" in overrides:
        body += f"window {{ width: {int(overrides['width'])}px; }}\n"
    write_block(ROFI_CONFIG, CSS_MARKERS, body)


def mako_global_section(text):
    values = {}
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            break
        if "=" in stripped and not stripped.startswith("#"):
            key, _, value = stripped.partition("=")
            values[key.strip()] = value.strip()
    return values


def read_mako():
    text, _, overrides = split_block(read_text(MAKO_CONFIG), HASH_MARKERS)
    values = mako_global_section(text)
    try:
        timeout = int(values.get("default-timeout", "0")) // 1000
    except ValueError:
        timeout = 0
    try:
        width = int(values.get("width", "300"))
    except ValueError:
        width = 300
    anchor = values.get("anchor", "top-right")
    base = {"timeout": timeout, "anchor": anchor, "width": width}
    return base, {key: value for key, value in overrides.items() if key in base}


def mako_location(text):
    match = re.search(r"^\[", text, re.MULTILINE)
    index = match.start() if match else len(text)
    return index, index


def write_mako(overrides):
    body = state_line("#", overrides)
    if "timeout" in overrides:
        body += f"default-timeout={int(overrides['timeout']) * 1000}\n"
    if "anchor" in overrides:
        body += f"anchor={overrides['anchor']}\n"
    if "width" in overrides:
        body += f"width={int(overrides['width'])}\n"
    write_block(MAKO_CONFIG, HASH_MARKERS, body, mako_location)
    if process_running("mako"):
        run_command(["makoctl", "reload"])


def read_idle():
    if not HYPRIDLE_CONFIG.exists():
        return dict(IDLE_UNSET)
    _, _, state = split_block(read_text(HYPRIDLE_CONFIG), HASH_MARKERS)
    values = dict(IDLE_UNSET)
    values.update({key: state[key] for key in IDLE_UNSET if key in state})
    return values


def write_idle(values):
    if "function RiceSettingsScreenOff" not in read_text(HYPRLAND_CONFIG):
        write_hyprland(read_hyprland()[1])
    dpms_on = "hyprctl dispatch RiceSettingsScreenOn"
    dpms_off = "hyprctl dispatch RiceSettingsScreenOff"
    lines = [state_line("#", values), "general {\n", f"    lock_cmd = {LOCK_SCRIPT}\n"]
    if values["lock_before_sleep"]:
        lines.append("    before_sleep_cmd = loginctl lock-session\n")
    lines.append(f"    after_sleep_cmd = {dpms_on}\n}}\n")
    for minutes, on_timeout, on_resume in (
        (values["lock_after"], "loginctl lock-session", None),
        (values["screen_off_after"], dpms_off, dpms_on),
        (values["sleep_after"], "systemctl suspend", None),
    ):
        if minutes > 0:
            lines.append(f"\nlistener {{\n    timeout = {int(minutes) * 60}\n    on-timeout = {on_timeout}\n")
            if on_resume:
                lines.append(f"    on-resume = {on_resume}\n")
            lines.append("}\n")
    write_block(HYPRIDLE_CONFIG, HASH_MARKERS, "".join(lines))
    if not shutil.which("hypridle"):
        raise SettingsError("saved, but hypridle is not installed: sudo pacman -S hypridle")
    if process_running("hypridle"):
        subprocess.run(["pkill", "-x", "hypridle"], capture_output=True)
    try:
        subprocess.run(["setsid", "-f", "hypridle"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=COMMAND_TIMEOUT_SECONDS, check=True)
    except (OSError, subprocess.SubprocessError) as error:
        raise SettingsError(f"hypridle failed to start: {error}")


def read_lock():
    _, block, state = split_block(read_text(HYPRLOCK_TEMPLATE), HASH_MARKERS)
    values = dict(LOCK_DEFAULTS)
    values.update({key: state[key] for key in LOCK_DEFAULTS if key in state})
    return values, bool(block)


def hyprlock_widget(kind, properties):
    lines = [f"{kind} {{", "    monitor ="]
    lines += [f"    {key} = {value}" for key, value in properties]
    return "\n".join(lines) + "\n}\n\n"


def clock_text(hour_format, accent, include_hours=True, include_minutes=True):
    hours_color = "{{accent.hex}}" if accent else "{{login_text.hex}}"
    minutes_color = "{{login_muted.hex}}"
    parts = ""
    if include_hours:
        parts += f"<span foreground='##{hours_color}'>{hour_format}</span>"
    if include_minutes:
        parts += f"<span foreground='##{minutes_color}'>{':' if include_hours else ''}%M</span>"
    return f'cmd[update:1000] date +"{parts}"'


def text_label(text, size, family, position, valign="center"):
    return hyprlock_widget("label", (
        ("text", text), ("color", "rgb({{login_text.hex}})"), ("font_size", size), ("font_family", family),
        ("text_align", "center"), ("position", position), ("halign", "center"), ("valign", valign),
    ))


def safe_display_name(name):
    cleaned = "".join(character for character in name if character.isprintable() and character not in "$\n").strip()[:32]
    if not cleaned or cleaned == getpass.getuser():
        return "$USER"
    return cleaned.replace("#", "##")


def clock_family(name):
    for label, family, _ in CLOCK_FONTS:
        if label == name:
            return "Noto Sans Bold" if label == "Default" else family
    return "Noto Sans Bold"


def lock_block_body(values, session_text, display_name):
    family = clock_family(values["clock_font"])
    hour_format = "%H" if values["clock_24h"] else "%I"
    session = session_text if values["power_buttons"] else "".join(
        f"# {line}" if line.strip() else line for line in session_text.splitlines(keepends=True)
    )
    body = state_line("#", values) + SESSION_BEGIN + "\n" + session + SESSION_END + "\n"
    source = values["background_source"]
    path = {"screenshot": "screenshot", "wallpaper": "{{wallpaper}}", "color": ""}[source]
    body += hyprlock_widget("background", (
        ("path", path), ("color", "rgb({{background.hex}})"), ("blur_passes", int(values["blur"])),
        ("blur_size", 7), ("brightness", f"{float(values['brightness']):.2f}"), ("zindex", -1),
    ))
    style = values["clock_style"]
    greeting_position = {"big": "0, 308", "stacked": "0, 372", "minimal": "0, 210"}[style]
    if values["greeting"]:
        body += text_label("cmd[update:60000] $HOME/.config/hypr/lock/lock_info.py greeting", 18, "Noto Sans", greeting_position)
    if style == "big":
        body += text_label(clock_text(hour_format, values["accent_clock"]), 84, family, "0, 210")
        date_position, date_size, date_valign = "0, 112", 20, "center"
    elif style == "stacked":
        body += text_label(clock_text(hour_format, values["accent_clock"], include_minutes=False), 76, family, "0, 282")
        body += text_label(clock_text(hour_format, values["accent_clock"], include_hours=False), 76, family, "0, 186")
        date_position, date_size, date_valign = "0, 104", 20, "center"
    else:
        body += text_label(clock_text(hour_format, values["accent_clock"]), 28, family, "0, -36", "top")
        date_position, date_size, date_valign = "0, -82", 14, "top"
    if values["show_date"]:
        body += text_label('cmd[update:60000] date +"%A, %-d %B %Y"', date_size, "Noto Sans", date_position, date_valign)
    if values["profile_picture"]:
        body += hyprlock_widget("image", (
            ("path", "$HOME/.config/hypr/lock/avatar.png"), ("size", 200), ("rounding", -1), ("border_size", 3),
            ("border_color", "rgba({{login_card_border.hex}})"), ("position", "0, -40"), ("halign", "center"), ("valign", "center"),
        ))
    body += text_label(safe_display_name(display_name), 17, "Noto Sans Bold", "0, -166")
    field = values["password_field"]
    line_style = field == "line"
    body += hyprlock_widget("input-field", (
        ("size", "340, 42"), ("outline_thickness", 0 if line_style else 2), ("dots_size", 0.22), ("dots_spacing", 0.35),
        ("dots_center", "true"), ("outer_color", "rgba({{primary.hex}}ff)"),
        ("inner_color", "rgba(00000000)" if line_style else "rgba({{login_field.hex}})"),
        ("font_color", "rgb({{login_text.hex}})"), ("check_color", "rgba({{accent.hex}}ff)"),
        ("fail_color", "rgba({{urgent.hex}}ff)"), ("capslock_color", "rgba({{urgent.hex}}ff)"),
        ("placeholder_text", '<span foreground="##{{login_muted.hex}}">Password</span>'),
        ("fail_text", '<span foreground="##{{urgent.hex}}">Wrong password</span>'),
        ("fade_on_empty", "false"), ("rounding", {"pill": -1, "box": 10, "line": 0}[field]),
        ("position", "0, -220"), ("halign", "center"), ("valign", "center"),
    ))
    if line_style:
        body += hyprlock_widget("shape", (
            ("size", "340, 2"), ("color", "rgb({{login_text.hex}})"), ("rounding", 0), ("border_size", 0),
            ("position", "0, -242"), ("halign", "center"), ("valign", "center"),
        ))
    return body.rstrip("\n") + "\n"


def current_session_text(template):
    found = block_span(template, HASH_MARKERS)
    if found:
        block = template[found[0]:found[1]]
        start = block.find(SESSION_BEGIN + "\n")
        end = block.find(SESSION_END + "\n")
        if start == -1 or end == -1:
            raise SettingsError("lock block is missing its session section, restore hyprlock.conf from the backup")
        raw = block[start + len(SESSION_BEGIN) + 1:end]
        return "".join(line[2:] if line.startswith("# ") else line for line in raw.splitlines(keepends=True))
    if template.count(SESSION_CARD_ANCHOR) != 1:
        raise SettingsError("hyprlock template layout changed, the lock block cannot be placed safely")
    start = template.find(SESSION_CARD_ANCHOR)
    greeting = template.find(GREETING_ANCHOR, start)
    if greeting == -1:
        raise SettingsError("hyprlock template greeting label not found, the lock block cannot be placed safely")
    return template[start:greeting]


def lock_widgets_location(text):
    start = text.find(SESSION_CARD_ANCHOR)
    field = text.find(INPUT_FIELD_ANCHOR, start)
    end = text.find("\n}\n", field + 1) if field != -1 else -1
    if start == -1 or field == -1 or end == -1:
        raise SettingsError("hyprlock template layout changed, the lock block cannot be placed safely")
    return start, end + 3


def render_lock_screen():
    import theme_switch
    name = theme_switch.current_theme() or theme_switch.DEFAULT_THEME
    theme_dir, palette = theme_switch.load_palette(name)
    wallpaper = theme_switch.find_wallpaper(theme_dir, palette)
    derived = {"prompt": theme_switch.mix_hex(palette["accent"], "#000000", theme_switch.PROMPT_DARKEN)}
    full_palette = {**palette, **derived, **theme_switch.login_colors(palette, wallpaper)}
    template = read_text(HYPRLOCK_TEMPLATE)
    content = theme_switch.render(template, full_palette, HYPRLOCK_TEMPLATE, str(wallpaper) if wallpaper else "")
    if content != read_text(HYPRLOCK_CONFIG):
        atomic_write(HYPRLOCK_CONFIG, content)


def write_lock(values, display_name):
    template = read_text(HYPRLOCK_TEMPLATE)
    if not template:
        raise SettingsError(f"{HYPRLOCK_TEMPLATE} is missing")
    session_text = current_session_text(template)
    write_block(HYPRLOCK_TEMPLATE, HASH_MARKERS, lock_block_body(values, session_text, display_name), lock_widgets_location)
    render_lock_screen()


def installed_font_families():
    try:
        output = subprocess.run(["fc-list", ":", "family"], capture_output=True, text=True, timeout=COMMAND_TIMEOUT_SECONDS).stdout
    except (OSError, subprocess.TimeoutExpired):
        return set()
    families = set()
    for line in output.splitlines():
        families.update(part.strip() for part in line.split(","))
    return families


def download_font(label, family, query):
    request = urllib.request.Request(
        "https://fonts.googleapis.com/css2?family=" + urllib.parse.quote(query, safe=":@;"),
        headers={"User-Agent": "Wget/1.21"},
    )
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            stylesheet_text = response.read(200_000).decode("utf-8", "replace")
        match = re.search(r"url\((https://fonts\.gstatic\.com/[^)]+\.ttf)\)", stylesheet_text)
        if not match:
            raise SettingsError(f"Google Fonts has no TrueType file for {label}")
        with urllib.request.urlopen(match.group(1), timeout=30) as response:
            data = response.read(10_000_000)
    except (OSError, ValueError) as error:
        raise SettingsError(f"{label} download failed: {error}")
    FONT_DIR.mkdir(parents=True, exist_ok=True)
    target = FONT_DIR / (family.replace(" ", "") + ".ttf")
    temporary = target.with_name(f".{target.name}.tmp")
    temporary.write_bytes(data)
    os.replace(temporary, target)
    run_command(["fc-cache", "-f", str(FONT_DIR)], timeout=60)
    if family not in installed_font_families():
        raise SettingsError(f"{label} was downloaded but fontconfig does not list it")


def read_settings():
    try:
        loaded = json.loads(SETTINGS_FILE.read_text())
        settings = loaded if isinstance(loaded, dict) else {}
    except (OSError, ValueError):
        settings = {}
    settings.setdefault("display_name", getpass.getuser())
    settings.setdefault("manage_lock_screen", True)
    return settings


def write_settings(settings):
    atomic_write(SETTINGS_FILE, json.dumps(settings, indent=2) + "\n", backup=False)


def read_distro():
    values = {}
    try:
        for line in Path("/etc/os-release").read_text().splitlines():
            key, _, value = line.partition("=")
            values[key] = value.strip().strip('"')
    except OSError:
        pass
    name = values.get("NAME", "Linux")
    glyph = {"arch": "", "nixos": "", "fedora": "", "debian": "", "ubuntu": ""}.get(values.get("ID", ""), "")
    return name, glyph


def read_themes():
    import theme_switch
    themes = []
    for name in theme_switch.available_themes():
        try:
            _, palette = theme_switch.load_palette(name)
        except Exception:
            continue
        themes.append((name, palette))
    return themes, theme_switch.current_theme() or theme_switch.DEFAULT_THEME


def theme_title(name):
    return name.replace("-", " ").replace("_", " ").title()


def read_theme_state():
    import theme_switch
    return theme_switch.current_theme() or theme_switch.DEFAULT_THEME, load_palette()


def load_avatar(size):
    try:
        return GdkPixbuf.Pixbuf.new_from_file_at_scale(str(AVATAR_FILE), size, size, True)
    except GLib.Error:
        return None


def save_avatar(source):
    try:
        pixbuf = GdkPixbuf.Pixbuf.new_from_file(str(source))
    except GLib.Error as error:
        raise SettingsError(f"cannot open picture: {error.message}")
    side = min(pixbuf.get_width(), pixbuf.get_height())
    square = pixbuf.new_subpixbuf((pixbuf.get_width() - side) // 2, (pixbuf.get_height() - side) // 2, side, side)
    scaled = square.scale_simple(min(side, AVATAR_SAVE_SIZE), min(side, AVATAR_SAVE_SIZE), GdkPixbuf.InterpType.HYPER)
    atomic_write_bytes(AVATAR_FILE, lambda temporary: scaled.savev(str(temporary), "png", [], []))


def focused_monitor_geometry():
    try:
        monitors = json.loads(subprocess.run(["hyprctl", "monitors", "-j"], capture_output=True, text=True, timeout=2).stdout)
        focused = next((monitor for monitor in monitors if monitor.get("focused")), monitors[0])
        scale = focused.get("scale") or 1
        return focused["x"], focused["y"], int(focused["width"] / scale), int(focused["height"] / scale)
    except (OSError, ValueError, KeyError, IndexError, StopIteration, subprocess.TimeoutExpired):
        return None


def load_everything():
    settings = read_settings()
    lock_values, lock_block_exists = read_lock()
    distro = read_distro()
    try:
        themes, current_theme = read_themes()
    except Exception:
        themes, current_theme = [], ""
    errors = []
    pages = {}
    for key, reader in (("hyprland", read_hyprland), ("waybar", read_waybar), ("rofi", read_rofi), ("mako", read_mako)):
        try:
            pages[key] = reader()
        except SettingsError as error:
            errors.append(str(error))
    return {
        "settings": settings, "lock": lock_values, "lock_block_exists": lock_block_exists, "idle": read_idle(),
        "pages": pages, "distro": distro, "themes": themes, "current_theme": current_theme,
        "avatar": load_avatar(96), "fonts": installed_font_families(), "monitor": focused_monitor_geometry(),
        "hypridle_installed": bool(shutil.which("hypridle")), "errors": errors,
    }


def play_sound(name):
    sound = SOUNDS_DIR / name
    if sound.is_file() and shutil.which("pw-play"):
        threading.Thread(target=lambda: subprocess.run(["pw-play", str(sound)], capture_output=True), daemon=True).start()


def readable_on(background, candidates=("#ffffff", ON_LIGHT_COLOR)):
    from theme_switch import contrast_ratio
    return max(candidates, key=lambda color: contrast_ratio(color, background))


def worst_case_surface(palette, tint):
    from theme_switch import mix_hex
    panel = mix_hex(palette["background"], "#ffffff", 1 - PANEL_OPACITY)
    return mix_hex(panel, palette["foreground"], tint)


def link_color(palette):
    from theme_switch import contrast_ratio
    accent = palette["accent"]
    return accent if contrast_ratio(accent, worst_case_surface(palette, 0)) >= TEXT_CONTRAST else palette["foreground"]


def secondary_alpha(palette):
    from theme_switch import contrast_ratio, mix_hex
    surface = worst_case_surface(palette, GROUP_TINT)
    alpha = SECONDARY_ALPHA
    while alpha < 1.0 and contrast_ratio(mix_hex(surface, palette["foreground"], alpha), surface) < TEXT_CONTRAST:
        alpha = round(alpha + 0.02, 2)
    return min(alpha, 1.0)


def muted_color(palette):
    from theme_switch import contrast_ratio, mix_hex
    surface = worst_case_surface(palette, GROUP_TINT)
    amount = MUTED_MIX
    color = mix_hex(palette["foreground"], palette["background"], amount)
    while amount > 0 and contrast_ratio(color, surface) < ICON_CONTRAST:
        amount = round(amount - 0.05, 2)
        color = mix_hex(palette["foreground"], palette["background"], max(amount, 0))
    return color


def stylesheet(palette):
    foreground = palette["foreground"]
    accent = palette["accent"]
    link = link_color(palette)
    on_accent = readable_on(accent)
    on_urgent = readable_on(palette["urgent"])
    secondary = secondary_alpha(palette)
    return f"""
    window {{ background-color: transparent; }}
    .panel {{
        background-color: {rgba(palette['background'], PANEL_OPACITY)};
        border: 1px solid {rgba(foreground, 0.12)};
        border-radius: 14px;
    }}
    .panel label {{ color: {foreground}; }}
    .panel scrolledwindow, .panel viewport, .panel flowbox, .panel flowboxchild, .panel stack {{ background-color: transparent; border: none; }}
    .sidebar {{
        background-color: {rgba(foreground, 0.035)}; border-right: 1px solid {rgba(foreground, 0.10)};
        border-radius: 14px 0 0 14px; padding: 12px 8px;
    }}
    .sidebar-group {{ margin-top: 12px; }}
    .nav-row {{
        background-image: none; background-color: transparent; border: none; box-shadow: none; text-shadow: none;
        border-radius: 7px; padding: 3px 8px; min-height: 26px;
    }}
    .nav-row:hover {{ background-color: {rgba(foreground, 0.06)}; }}
    .nav-row.active {{ background-color: {rgba(foreground, 0.13)}; }}
    .profile-row {{ padding: 6px 8px; }}
    .profile-name {{ font-size: 1.05rem; font-weight: 700; }}
    .nav-label {{ font-size: 0.975rem; }}
    .nav-row.active .nav-label {{ font-weight: 600; }}
    .panel .nav-value {{ font-size: 0.9rem; color: {rgba(foreground, secondary)}; }}
    .icon-tile {{ min-width: 22px; min-height: 22px; border-radius: 6px; }}
    .tile-primary {{ background-color: {palette['primary']}; }}
    .tile-secondary {{ background-color: {palette['secondary']}; }}
    .tile-accent {{ background-color: {accent}; }}
    .close-button {{
        background-image: none; background-color: transparent; border: none; box-shadow: none; text-shadow: none;
        border-radius: 999px; padding: 0; min-height: 28px; min-width: 28px; margin: 10px 10px 0 0;
    }}
    .close-button:hover {{ background-color: {rgba(foreground, 0.08)}; }}
    .content {{ padding: 18px 28px 28px 28px; }}
    .large-title {{ font-size: 1.5rem; font-weight: 700; margin: 0 2px 2px 2px; }}
    .page-description {{ font-size: 0.975rem; color: {rgba(foreground, secondary)}; margin: 0 2px; }}
    .page-actions {{ margin: 10px 2px 0 2px; }}
    .group-header {{ font-size: 0.975rem; font-weight: 700; margin: 18px 4px 6px 4px; }}
    .group-footer {{ font-size: 0.863rem; color: {rgba(foreground, secondary)}; margin: 5px 4px 0 4px; }}
    .group {{ background-color: {rgba(foreground, GROUP_TINT)}; border-radius: 9px; border: 1px solid {rgba(foreground, 0.06)}; }}
    .group-spaced {{ margin-top: 14px; }}
    .group separator {{ background-color: {rgba(foreground, 0.10)}; min-height: 1px; margin: 0 12px; }}
    .row-card {{ padding: 6px 12px; min-height: 24px; }}
    .row-title {{ font-size: 0.975rem; }}
    .row-subtitle {{ font-size: 0.863rem; color: {rgba(foreground, secondary)}; }}
    .panel .row-value, .panel .value-label {{ font-size: 0.975rem; color: {rgba(foreground, secondary)}; }}
    .value-label {{ min-width: 48px; }}
    .pill-primary, .pill-secondary {{
        background-image: none; border: none; box-shadow: none; text-shadow: none;
        border-radius: 7px; padding: 0 12px; min-height: 28px;
    }}
    .pill-primary {{ background-color: {accent}; }}
    .panel .pill-primary label {{ color: {on_accent}; font-weight: 600; font-size: 0.975rem; }}
    .pill-primary:hover {{ opacity: 0.88; }}
    .pill-secondary {{ background-color: {rgba(foreground, 0.09)}; }}
    .panel .pill-secondary label {{ color: {link}; font-weight: 600; font-size: 0.975rem; }}
    .pill-secondary:hover {{ background-color: {rgba(foreground, 0.15)}; }}
    .segmented {{ background-color: {rgba(foreground, 0.10)}; border-radius: 7px; padding: 2px; }}
    .segmented button {{
        background-image: none; border: none; box-shadow: none; text-shadow: none;
        background-color: transparent; border-radius: 5px; padding: 0 10px; min-height: 22px;
    }}
    .segmented button label {{ font-size: 0.9rem; font-weight: 500; }}
    .segmented button:hover {{ background-color: {rgba(foreground, 0.08)}; }}
    .segmented button.selected {{ background-color: {rgba(foreground, 0.24)}; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25); }}
    .segmented button.selected label {{ font-weight: 700; }}
    scale {{ padding: 0; min-height: 24px; }}
    scale trough {{ background-color: {rgba(foreground, 0.22)}; border-radius: 2px; min-height: 4px; border: none; }}
    scale trough highlight {{ background-image: none; background-color: {accent}; border-radius: 2px; border: none; }}
    scale slider {{
        background-image: none; background-color: #ffffff; border-radius: 999px;
        min-width: 20px; min-height: 20px; margin: -8px; border: none; box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
    }}
    .keyboard-navigation scale:focus slider {{ box-shadow: 0 0 0 3px {accent}; }}
    .preview-card {{
        background-image: none; box-shadow: none; text-shadow: none;
        background-color: {rgba(foreground, GROUP_TINT)}; border-radius: 9px; padding: 8px 6px 6px 6px;
        border: 2px solid transparent;
    }}
    .preview-card:hover {{ background-color: {rgba(foreground, 0.11)}; }}
    .preview-card.selected {{ border-color: {accent}; }}
    .card-name {{ font-size: 0.9rem; font-weight: 600; }}
    .check-badge {{ background-color: #f4f4f5; border-radius: 999px; min-width: 18px; min-height: 18px; }}
    .keyboard-navigation .nav-row:focus, .keyboard-navigation .pill-primary:focus,
    .keyboard-navigation .pill-secondary:focus, .keyboard-navigation .segmented button:focus,
    .keyboard-navigation .preview-card:focus, .keyboard-navigation .close-button:focus {{
        box-shadow: inset 0 0 0 2px {accent};
    }}
    .keyboard-navigation entry:focus {{ box-shadow: inset 0 0 0 2px {accent}; }}
    switch {{
        background-image: none; background-color: {rgba(foreground, 0.18)}; border: none; box-shadow: none;
        border-radius: 999px; min-width: 0; min-height: 0; padding: 0 2px; margin: 0;
        transition: background-color 200ms ease-out;
    }}
    switch:checked {{ background-color: {accent}; }}
    switch slider {{
        background-image: none; background-color: #ffffff; border: none; border-radius: 999px;
        min-width: 18px; min-height: 18px; margin: 2px 0; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.3);
        transition: all 200ms ease-out;
    }}
    switch image {{ color: transparent; -gtk-icon-source: none; }}
    switch:disabled {{ opacity: 0.5; }}
    .keyboard-navigation switch:focus {{ box-shadow: 0 0 0 3px {rgba(accent, 0.6)}; }}
    .panel label.toast {{
        background-color: {rgba(foreground, 0.94)}; color: {palette['background']}; border-radius: 999px;
        padding: 7px 16px; margin: 0 24px 16px 24px; font-size: 0.9rem; font-weight: 600;
    }}
    .panel label.toast.error {{ background-color: {palette['urgent']}; color: {on_urgent}; }}
    entry {{
        background-image: none; background-color: {rgba(foreground, 0.08)}; color: {foreground};
        border: 1px solid {rgba(foreground, 0.10)}; border-radius: 6px; padding: 0 8px; box-shadow: none;
        caret-color: {foreground}; min-height: 26px; font-size: 0.975rem;
    }}
    entry:focus {{ border-color: {accent}; box-shadow: inset 0 0 0 1px {accent}; }}
    .dimmed {{ opacity: 0.45; }}
    scrollbar {{ background-color: transparent; border: none; }}
    scrollbar slider {{ background-color: {rgba(foreground, 0.18)}; border-radius: 999px; min-width: 4px; border: none; }}
    """


def add_class(widget, *names):
    context = widget.get_style_context()
    for name in names:
        context.add_class(name)
    return widget


def set_class(widget, name, enabled):
    context = widget.get_style_context()
    if enabled:
        context.add_class(name)
    else:
        context.remove_class(name)


def rounded_rectangle(context, x, y, width, height, radius):
    radius = min(radius, width / 2, height / 2)
    context.new_sub_path()
    context.arc(x + width - radius, y + radius, radius, -math.pi / 2, 0)
    context.arc(x + width - radius, y + height - radius, radius, 0, math.pi / 2)
    context.arc(x + radius, y + height - radius, radius, math.pi / 2, math.pi)
    context.arc(x + radius, y + radius, radius, math.pi, 3 * math.pi / 2)
    context.close_path()


def hex_to_rgb(color):
    color = color.lstrip("#")
    return tuple(int(color[index:index + 2], 16) / 255 for index in (0, 2, 4))


class PillSwitch(Gtk.Switch):
    def __init__(self, active, on_toggled):
        super().__init__()
        self.on_toggled = on_toggled
        self.set_valign(Gtk.Align.CENTER)
        Gtk.Switch.set_active(self, active)
        self.handler_id = self.connect("notify::active", lambda *_: self.on_toggled(self.get_active()))

    def set_active(self, active, animate=False):
        self.handler_block(self.handler_id)
        Gtk.Switch.set_active(self, active)
        self.handler_unblock(self.handler_id)


class Segmented(Gtk.Box):
    def __init__(self, options, selected, on_changed):
        super().__init__(spacing=4, homogeneous=True)
        add_class(self, "segmented")
        self.set_valign(Gtk.Align.CENTER)
        self.buttons = {}
        self.on_changed = on_changed
        for value, label in options:
            button = Gtk.Button(label=label)
            button.set_relief(Gtk.ReliefStyle.NONE)
            button.connect("clicked", lambda _button, chosen=value: self.choose(chosen))
            self.buttons[value] = button
            self.pack_start(button, True, True, 0)
        self.set_selected(selected)

    def set_selected(self, selected):
        self.selected = selected
        for value, button in self.buttons.items():
            set_class(button, "selected", value == selected)

    def choose(self, value):
        if value == self.selected:
            return
        self.set_selected(value)
        self.on_changed(value)


class Avatar(Gtk.DrawingArea):
    def __init__(self, pixbuf, size):
        super().__init__()
        self.pixbuf = pixbuf
        self.size = size
        self.set_size_request(size, size)
        self.set_valign(Gtk.Align.CENTER)
        self.connect("draw", self.on_draw)

    def set_pixbuf(self, pixbuf):
        self.pixbuf = pixbuf
        self.queue_draw()

    def on_draw(self, _widget, context):
        size = self.size
        context.arc(size / 2, size / 2, size / 2, 0, 2 * math.pi)
        context.clip()
        if self.pixbuf:
            scale = size / min(self.pixbuf.get_width(), self.pixbuf.get_height())
            context.scale(scale, scale)
            Gdk.cairo_set_source_pixbuf(
                context, self.pixbuf,
                (size / scale - self.pixbuf.get_width()) / 2, (size / scale - self.pixbuf.get_height()) / 2,
            )
            context.paint()
        else:
            context.set_source_rgba(1, 1, 1, 0.15)
            context.paint()
        return False


class ThemePreview(Gtk.DrawingArea):
    def __init__(self, palette):
        super().__init__()
        self.palette = palette
        self.set_size_request(-1, 78)
        self.connect("draw", self.on_draw)

    def on_draw(self, _widget, context):
        width, height = self.get_allocated_width(), self.get_allocated_height()
        palette = self.palette
        rounded_rectangle(context, 0, 0, width, height, 9)
        context.set_source_rgb(*hex_to_rgb(palette.get("background", "#000000")))
        context.fill()
        rounded_rectangle(context, 8, 8, width - 16, 12, 6)
        context.set_source_rgb(*hex_to_rgb(palette.get("surface", "#333333")))
        context.fill()
        rounded_rectangle(context, 12, 11, 22, 6, 3)
        context.set_source_rgb(*hex_to_rgb(palette.get("accent", "#ffffff")))
        context.fill()
        rounded_rectangle(context, 8, 26, (width - 22) * 0.6, height - 34, 7)
        context.set_source_rgb(*hex_to_rgb(palette.get("surface", "#333333")))
        context.fill()
        rounded_rectangle(context, 14 + (width - 22) * 0.6, 26, (width - 22) * 0.4, height - 34, 7)
        context.set_source_rgb(*hex_to_rgb(palette.get("primary", "#555555")))
        context.fill()
        for index, key in enumerate(("primary", "secondary", "accent", "foreground")):
            context.arc(18 + index * 14, height - 18, 5, 0, 2 * math.pi)
            context.set_source_rgb(*hex_to_rgb(palette.get(key, "#ffffff")))
            context.fill()
        return False


class RiceSettings:
    def __init__(self, state, initial_page="home"):
        self.state = state
        self.initial_page = initial_page if initial_page in NAV_TITLES else "home"
        self.current_page = "home"
        self.nav_buttons = {}
        self.theme_value_label = None
        self.palette = load_palette()
        self.settings = state["settings"]
        self.lock_values = dict(state["lock"])
        self.idle_values = dict(state["idle"])
        self.page_bases = {key: value[0] for key, value in state["pages"].items()}
        self.page_overrides = {key: dict(value[1]) for key, value in state["pages"].items()}
        self.executor = concurrent.futures.ThreadPoolExecutor(max_workers=1)
        self.debounce_sources = {}
        self.debounce_actions = {}
        self.status_source = None
        self.fade_tick = None
        self.closing = False
        self.downloading_fonts = set()
        self.installed_fonts = set(state["fonts"])
        self.lock_controls = []
        self.font_cards = {}
        self.theme_cards = {}
        self.reset_handlers = {}
        self.icon_images = []
        self.status_labels = []
        self.provider = Gtk.CssProvider()
        self.provider.load_from_data(stylesheet(self.palette).encode())
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), self.provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.build()

    def build(self):
        self.window = Gtk.Window()
        GtkLayerShell.init_for_window(self.window)
        GtkLayerShell.set_layer(self.window, GtkLayerShell.Layer.OVERLAY)
        GtkLayerShell.set_namespace(self.window, "kewl-rice-settings")
        GtkLayerShell.set_exclusive_zone(self.window, -1)
        GtkLayerShell.set_keyboard_mode(self.window, GtkLayerShell.KeyboardMode.EXCLUSIVE)
        width, height = self.window_size()
        visual = self.window.get_screen().get_rgba_visual()
        if visual:
            self.window.set_visual(visual)
        self.window.set_app_paintable(True)
        self.window.connect("key-press-event", self.on_key)
        self.pointer_gesture = Gtk.GestureMultiPress.new(self.window)
        self.pointer_gesture.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        self.pointer_gesture.connect("pressed", lambda *_: self.set_keyboard_navigation(False))
        self.window.connect("delete-event", lambda *_: self.close() or True)
        self.panel = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        add_class(self.panel, "panel")
        self.panel.set_size_request(width, height)
        self.panel.set_opacity(0)
        self.window.add(self.panel)
        self.panel.pack_start(self.build_sidebar(), False, False, 0)
        self.stack = Gtk.Stack()
        self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        self.stack.set_transition_duration(PAGE_FADE_MILLISECONDS)
        body = Gtk.Overlay()
        body.add(self.stack)
        close_button = add_class(Gtk.Button(), "close-button")
        close_button.set_relief(Gtk.ReliefStyle.NONE)
        close_button.add(self.icon("x-mark", BUTTON_ICON_SIZE))
        close_button.set_tooltip_text("Close")
        close_button.get_accessible().set_name("Close")
        close_button.set_halign(Gtk.Align.END)
        close_button.set_valign(Gtk.Align.START)
        close_button.connect("clicked", lambda *_: self.close())
        body.add_overlay(close_button)
        self.toast = add_class(Gtk.Label(label=""), "toast")
        self.toast.set_halign(Gtk.Align.CENTER)
        self.toast.set_valign(Gtk.Align.END)
        self.toast.set_line_wrap(True)
        self.toast.set_max_width_chars(60)
        self.toast.set_justify(Gtk.Justification.CENTER)
        self.toast.set_no_show_all(True)
        self.status_labels.append(self.toast)
        body.add_overlay(self.toast)
        self.panel.pack_start(body, True, True, 0)
        for key, builder in (
            ("home", self.build_home_page), ("waybar", self.build_waybar_page), ("hyprland", self.build_hyprland_page),
            ("rofi", self.build_rofi_page), ("theme", self.build_theme_page),
            ("notifications", self.build_notifications_page), ("lock", self.build_lock_page),
        ):
            page = builder()
            self.prune_empty_groups(page)
            self.stack.add_named(self.scrolled(page), key)
        if self.state["errors"]:
            self.show_status(self.state["errors"][0], error=True)

    def window_size(self):
        geometry = self.state["monitor"]
        if geometry:
            monitor_x, monitor_y, monitor_width, monitor_height = geometry
            display = Gdk.Display.get_default()
            for index in range(display.get_n_monitors()):
                monitor = display.get_monitor(index)
                rectangle = monitor.get_geometry()
                if rectangle.x == monitor_x and rectangle.y == monitor_y:
                    GtkLayerShell.set_monitor(self.window, monitor)
                    break
        else:
            monitor_width, monitor_height = 1920, 1080
        return min(WINDOW_MAX_WIDTH, int(monitor_width * WINDOW_WIDTH_RATIO)), min(WINDOW_MAX_HEIGHT, int(monitor_height * WINDOW_HEIGHT_RATIO))

    def scrolled(self, child):
        scrolled = Gtk.ScrolledWindow()
        scrolled.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scrolled.set_kinetic_scrolling(True)
        scrolled.set_overlay_scrolling(True)
        scrolled.add(child)
        return scrolled

    def build_sidebar(self):
        sidebar = add_class(Gtk.Box(orientation=Gtk.Orientation.VERTICAL), "sidebar")
        sidebar.set_size_request(SIDEBAR_WIDTH, -1)
        profile = add_class(Gtk.Button(), "nav-row", "profile-row")
        profile.set_relief(Gtk.ReliefStyle.NONE)
        line = Gtk.Box(spacing=10)
        self.sidebar_avatar = Avatar(self.state["avatar"], SIDEBAR_AVATAR_SIZE)
        line.pack_start(self.sidebar_avatar, False, False, 0)
        texts = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        texts.set_valign(Gtk.Align.CENTER)
        self.sidebar_name = add_class(Gtk.Label(label=self.settings["display_name"], xalign=0), "profile-name")
        self.sidebar_name.set_ellipsize(3)
        texts.pack_start(self.sidebar_name, False, False, 0)
        distro_name, _ = self.state["distro"]
        distro = add_class(Gtk.Label(label=distro_name, xalign=0), "row-subtitle")
        distro.set_ellipsize(3)
        texts.pack_start(distro, False, False, 0)
        line.pack_start(texts, True, True, 0)
        profile.add(line)
        profile.get_accessible().set_name(f"{self.settings['display_name']}, {NAV_TITLES['home']}")
        profile.connect("clicked", lambda *_: self.select_page("home"))
        self.nav_buttons["home"] = profile
        sidebar.pack_start(profile, False, False, 0)
        for keys in SIDEBAR_GROUPS:
            group = add_class(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1), "sidebar-group")
            for key in keys:
                group.pack_start(self.nav_row(key), False, False, 0)
            sidebar.pack_start(group, False, False, 0)
        return sidebar

    def nav_row(self, key):
        _, title, icon_name = next(entry for entry in NAV_ENTRIES if entry[0] == key)
        tile_key = TILE_COLORS[key]
        button = add_class(Gtk.Button(), "nav-row")
        button.set_relief(Gtk.ReliefStyle.NONE)
        line = Gtk.Box(spacing=9)
        tile = add_class(Gtk.Box(), "icon-tile", f"tile-{tile_key}")
        tile.set_valign(Gtk.Align.CENTER)
        image = self.icon(icon_name, TILE_ICON_SIZE, color=lambda: readable_on(self.palette[tile_key]))
        image.set_halign(Gtk.Align.CENTER)
        image.set_valign(Gtk.Align.CENTER)
        tile.set_center_widget(image)
        line.pack_start(tile, False, False, 0)
        line.pack_start(add_class(Gtk.Label(label=title, xalign=0), "nav-label"), True, True, 0)
        if key == "theme":
            self.theme_value_label = add_class(Gtk.Label(label=theme_title(self.state["current_theme"])), "nav-value")
            self.theme_value_label.set_ellipsize(3)
            line.pack_end(self.theme_value_label, False, False, 0)
        button.add(line)
        button.get_accessible().set_name(title)
        button.connect("clicked", lambda *_: self.select_page(key))
        self.nav_buttons[key] = button
        return button

    def group(self, box, spaced=True):
        group = add_class(Gtk.Box(orientation=Gtk.Orientation.VERTICAL), "group")
        if spaced:
            add_class(group, "group-spaced")
        box.pack_start(group, False, False, 0)
        box.current_group = group
        return group

    def add_to_group(self, group, widget, icon_inset=False):
        if group.get_children():
            separator = Gtk.Separator(orientation=Gtk.Orientation.HORIZONTAL)
            if icon_inset:
                add_class(separator, "icon-inset")
            group.pack_start(separator, False, False, 0)
        group.pack_start(widget, False, False, 0)

    def prune_empty_groups(self, box):
        for child in box.get_children():
            if child.get_style_context().has_class("group") and not child.get_children():
                child.destroy()

    def current_group(self, box):
        return getattr(box, "current_group", None) or self.group(box)

    def select_page(self, key):
        if self.stack.get_child_by_name(key) is None:
            key = "home"
        self.stack.set_visible_child_name(key)
        self.current_page = key
        for page, button in self.nav_buttons.items():
            set_class(button, "active", page == key)

    def scroll_pages_to_top(self):
        for page in self.stack.get_children():
            page.get_vadjustment().set_value(0)
        return False

    def page_box(self):
        return add_class(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0), "content")

    def icon(self, name, size, on_light=False, color=None):
        image = Gtk.Image()
        self.icon_images.append((image, name, size, on_light, color))
        self.paint_icon(image, name, size, on_light, color)
        return image

    def paint_icon(self, image, name, size, on_light, color=None):
        hex_color = color() if color else (ON_LIGHT_COLOR if on_light else self.palette["foreground"])
        pixbuf = icon_pixbuf(name, size, hex_color)
        if pixbuf:
            image.set_from_pixbuf(pixbuf)

    def repaint_icons(self):
        for image, name, size, on_light, color in self.icon_images:
            self.paint_icon(image, name, size, on_light, color)

    def page_header(self, title, text, buttons=()):
        header = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        header.pack_start(add_class(Gtk.Label(label=title, xalign=0), "large-title"), False, False, 0)
        description = add_class(Gtk.Label(label=text, xalign=0), "page-description")
        description.set_line_wrap(True)
        header.pack_start(description, False, False, 0)
        if buttons:
            actions = add_class(Gtk.Box(spacing=8), "page-actions")
            for label, icon_name, primary, handler in buttons:
                actions.pack_start(self.pill_button(label, icon_name, primary, handler), False, False, 0)
            header.pack_start(actions, False, False, 0)
        return header

    def pill_button(self, label, icon_name, primary, handler):
        button = add_class(Gtk.Button(), "pill-primary" if primary else "pill-secondary")
        button.set_relief(Gtk.ReliefStyle.NONE)
        button.set_valign(Gtk.Align.CENTER)
        inner = Gtk.Box(spacing=7)
        if icon_name:
            if primary:
                color = lambda: readable_on(self.palette["accent"])
            else:
                color = lambda: link_color(self.palette)
            inner.pack_start(self.icon(icon_name, BUTTON_ICON_SIZE, color=color), False, False, 0)
        inner.pack_start(Gtk.Label(label=label), False, False, 0)
        button.add(inner)
        button.connect("clicked", lambda *_: handler())
        return button

    def section(self, box, title, text=None):
        box.pack_start(add_class(Gtk.Label(label=title, xalign=0), "group-header"), False, False, 0)
        self.group(box, spaced=False)
        if text:
            footer = add_class(Gtk.Label(label=text, xalign=0), "group-footer")
            footer.set_line_wrap(True)
            box.pack_start(footer, False, False, 0)

    def row(self, box, title, subtitle, control):
        card = add_class(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6), "row-card")
        line = Gtk.Box(spacing=12)
        texts = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        texts.set_valign(Gtk.Align.CENTER)
        title_label = add_class(Gtk.Label(label=title, xalign=0), "row-title")
        title_label.set_line_wrap(True)
        texts.pack_start(title_label, False, False, 0)
        subtitle_label = add_class(Gtk.Label(label=subtitle or "", xalign=0), "row-subtitle")
        subtitle_label.set_line_wrap(True)
        subtitle_label.set_no_show_all(not subtitle)
        texts.pack_start(subtitle_label, False, False, 0)
        line.pack_start(texts, True, True, 0)
        card.pack_start(line, False, False, 0)
        if control is not None:
            control.set_valign(Gtk.Align.CENTER)
            value_label = getattr(control, "value_label", None)
            line.pack_end(control, False, False, 0)
            if value_label is not None:
                line.pack_end(value_label, False, False, 0)
            accessible_target = getattr(control, "scale", control)
            accessible_target.get_accessible().set_name(title)
            if subtitle:
                accessible_target.get_accessible().set_description(subtitle)
        self.add_to_group(self.current_group(box), card)
        card.subtitle_label = subtitle_label
        return card

    def slider(self, value, minimum, maximum, step, format_value, on_changed, digits=0):
        holder = Gtk.Box()
        value_label = add_class(Gtk.Label(label=format_value(value), xalign=1), "value-label")
        scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, minimum, maximum, step)
        scale.set_draw_value(False)
        scale.set_digits(digits)
        scale.set_value(value)
        scale.set_size_request(SLIDER_WIDTH, -1)
        scale.set_increments(step, step * 10)

        def snapped(widget):
            value = widget.get_value()
            if digits:
                on_changed(round(value, digits), value_label)
                return
            aligned = int(round((value - minimum) / step) * step + minimum)
            if aligned != value:
                widget.set_value(aligned)
                return
            on_changed(aligned, value_label)

        scale.connect("value-changed", snapped)
        holder.pack_start(scale, True, True, 0)
        holder.scale = scale
        holder.value_label = value_label
        return holder

    def switch(self, active, on_toggled):
        return PillSwitch(active, on_toggled)

    def submit(self, task, success_message="Applied", on_done=None):
        future = self.executor.submit(task)
        future.add_done_callback(lambda finished: GLib.idle_add(self.finish_task, finished, success_message, on_done))

    def finish_task(self, future, success_message, on_done):
        error = future.exception()
        if error is None:
            self.show_status(success_message)
        else:
            self.show_status(str(error), error=True)
        if on_done:
            on_done(error)
        return False

    def debounce(self, key, delay, action):
        source = self.debounce_sources.pop(key, None)
        if source:
            GLib.source_remove(source)
        self.debounce_actions[key] = action

        def fire():
            self.debounce_sources.pop(key, None)
            pending = self.debounce_actions.pop(key, None)
            if pending:
                pending()
            return False

        self.debounce_sources[key] = GLib.timeout_add(delay, fire)

    def flush_debounces(self):
        for source in self.debounce_sources.values():
            GLib.source_remove(source)
        self.debounce_sources.clear()
        actions = list(self.debounce_actions.values())
        self.debounce_actions.clear()
        for action in actions:
            action()

    def show_status(self, text, error=False):
        if self.status_source:
            GLib.source_remove(self.status_source)
            self.status_source = None
        for status in self.status_labels:
            status.set_label(text)
            set_class(status, "error", error)
            status.set_visible(bool(text))
        if not error:
            def clear():
                self.status_source = None
                for status in self.status_labels:
                    status.set_label("")
                    status.hide()
                return False
            self.status_source = GLib.timeout_add(STATUS_MILLISECONDS, clear)

    def page_value(self, page, key):
        return self.page_overrides.get(page, {}).get(key, self.page_bases.get(page, {}).get(key))

    def config_slider(self, box, page, key, title, subtitle, minimum, maximum, unit, writer, step=1):
        def format_value(value):
            return f"{value}{unit}"

        def changed(value, label):
            label.set_label(format_value(value))
            self.page_overrides.setdefault(page, {})[key] = value
            overrides = dict(self.page_overrides[page])
            self.debounce(f"{page}:{key}", SLIDER_DEBOUNCE_MILLISECONDS, lambda: self.submit(lambda: writer(overrides)))

        control = self.slider(self.page_value(page, key), minimum, maximum, step, format_value, changed)
        self.row(box, title, subtitle, control)
        return control

    def config_switch(self, box, page, key, title, subtitle, writer):
        def toggled(active):
            self.page_overrides.setdefault(page, {})[key] = active
            overrides = dict(self.page_overrides[page])
            self.submit(lambda: writer(overrides))

        control = self.switch(bool(self.page_value(page, key)), toggled)
        self.row(box, title, subtitle, control)
        return control

    def reset_page(self, page, writer, controls):
        self.page_overrides[page] = {}
        for key, control in controls.items():
            value = self.page_value(page, key)
            if isinstance(control, PillSwitch):
                control.set_active(bool(value), animate=True)
            elif isinstance(control, Segmented):
                control.set_selected(value)
            else:
                control.scale.set_value(value)
        for key in list(self.debounce_actions):
            if key.startswith(f"{page}:"):
                self.debounce_actions.pop(key, None)
                source = self.debounce_sources.pop(key, None)
                if source:
                    GLib.source_remove(source)
        self.page_overrides[page] = {}
        self.submit(lambda: writer({}), "Reset")

    def missing_page(self, box, page, path):
        if page in self.page_bases:
            return False
        self.row(box, "Not available", f"{path} could not be read", None)
        return True

    def build_home_page(self):
        box = self.page_box()
        box.pack_start(self.page_header(
            NAV_TITLES["home"],
            f"Everything here applies right away. Press {KEYBIND_LABEL} or click the gear on the bar to open this panel.",
        ), False, False, 0)
        self.section(box, "Profile", "How you show up here and on the lock screen.")
        avatar_control = Gtk.Box(spacing=14)
        self.home_avatar = Avatar(self.state["avatar"], 56)
        avatar_control.pack_start(self.home_avatar, False, False, 0)
        avatar_control.pack_start(self.pill_button("Choose picture", "photo", False, self.choose_avatar), False, False, 0)
        self.row(box, "Profile picture", "Shown in the sidebar and on the lock screen", avatar_control)
        entry = Gtk.Entry()
        entry.set_text(self.settings["display_name"])
        entry.set_max_length(32)
        entry.set_width_chars(22)
        entry.connect("changed", self.on_name_changed)
        entry.connect("activate", lambda *_: self.flush_debounces())
        self.row(box, "Display name", "Your name under the picture on the lock screen", entry)
        return box

    def on_name_changed(self, entry):
        name = entry.get_text().strip()
        if not name:
            return
        self.settings["display_name"] = name
        self.sidebar_name.set_label(name)
        settings = dict(self.settings)
        lock_values = dict(self.lock_values)

        def save():
            write_settings(settings)
            if settings["manage_lock_screen"]:
                write_lock(lock_values, settings["display_name"])

        self.debounce("home:name", ENTRY_DEBOUNCE_MILLISECONDS, lambda: self.submit(save))

    def choose_avatar(self):
        GtkLayerShell.set_keyboard_mode(self.window, GtkLayerShell.KeyboardMode.NONE)
        GtkLayerShell.set_layer(self.window, GtkLayerShell.Layer.BOTTOM)
        dialog = Gtk.FileChooserNative.new("Choose a profile picture", None, Gtk.FileChooserAction.OPEN, "Choose", "Cancel")
        image_filter = Gtk.FileFilter()
        image_filter.set_name("Images")
        image_filter.add_pixbuf_formats()
        dialog.add_filter(image_filter)
        dialog.connect("response", self.on_avatar_response)
        self.avatar_dialog = dialog
        dialog.show()

    def on_avatar_response(self, dialog, response):
        GtkLayerShell.set_layer(self.window, GtkLayerShell.Layer.OVERLAY)
        GtkLayerShell.set_keyboard_mode(self.window, GtkLayerShell.KeyboardMode.EXCLUSIVE)
        path = dialog.get_filename() if response == Gtk.ResponseType.ACCEPT else None
        dialog.destroy()
        self.avatar_dialog = None
        if not path:
            return
        result = {}

        def task():
            save_avatar(Path(path))
            result["pixbuf"] = load_avatar(96)

        def done(error):
            if error is None and result.get("pixbuf"):
                self.sidebar_avatar.set_pixbuf(result["pixbuf"])
                self.home_avatar.set_pixbuf(result["pixbuf"])

        self.submit(task, on_done=done)

    def build_waybar_page(self):
        box = self.page_box()
        controls = {}
        box.pack_start(self.page_header(
            "Waybar", "The bar along the top edge. It reloads the moment you change something.",
            (("Reset", "arrow-path", False, lambda: self.reset_page("waybar", write_waybar, controls)),),
        ), False, False, 0)
        self.section(box, "Look", "Text size for every module on the bar.")
        if self.missing_page(box, "waybar", WAYBAR_STYLE):
            return box
        controls["font_size"] = self.config_slider(box, "waybar", "font_size", "Font size", "Clock, workspaces and status icons", 9, 20, " px", write_waybar)
        return box

    def build_hyprland_page(self):
        box = self.page_box()
        controls = {}
        box.pack_start(self.page_header(
            "Hyprland", "Gaps, borders, blur and animations for every window.",
            (("Reset", "arrow-path", False, lambda: self.reset_page("hyprland", write_hyprland, controls)),),
        ), False, False, 0)
        if self.missing_page(box, "hyprland", HYPRLAND_CONFIG):
            return box
        self.section(box, "Layout", "Space around and between your windows.")
        controls["gaps_in"] = self.config_slider(box, "hyprland", "gaps_in", "Inner gaps", "Space between windows", 0, 30, " px", write_hyprland)
        controls["gaps_out"] = self.config_slider(box, "hyprland", "gaps_out", "Outer gaps", "Space between windows and the screen edge", 0, 60, " px", write_hyprland)
        controls["border_size"] = self.config_slider(box, "hyprland", "border_size", "Border size", "Width of the colored window border", 0, 10, " px", write_hyprland)
        controls["rounding"] = self.config_slider(box, "hyprland", "rounding", "Rounding", "Corner radius of every window", 0, 30, " px", write_hyprland)
        self.section(box, "Effects", "Glass and motion.")
        controls["blur_enabled"] = self.config_switch(box, "hyprland", "blur_enabled", "Blur", "Frosted glass behind see-through windows and the bar", write_hyprland)
        controls["blur_size"] = self.config_slider(box, "hyprland", "blur_size", "Blur size", "How far each pass spreads", 1, 20, "", write_hyprland)
        controls["blur_passes"] = self.config_slider(box, "hyprland", "blur_passes", "Blur passes", "More passes look smoother and cost more", 1, 6, "", write_hyprland)
        controls["animations"] = self.config_switch(box, "hyprland", "animations", "Animations", "Open, close and workspace motion", write_hyprland)
        return box

    def build_rofi_page(self):
        box = self.page_box()
        controls = {}
        writer = lambda overrides: write_rofi(overrides, self.page_bases.get("rofi", {}).get("font_family", "Noto Sans"))
        box.pack_start(self.page_header(
            "Rofi", "The window list. Changes show up the next time it opens.",
            (
                ("Open now", "arrow-top-right-on-square", True, self.open_rofi),
                ("Reset", "arrow-path", False, lambda: self.reset_page("rofi", writer, controls)),
            ),
        ), False, False, 0)
        if self.missing_page(box, "rofi", ROFI_CONFIG):
            return box
        self.section(box, "Look", "Size of the list window and its text.")
        controls["font_size"] = self.config_slider(box, "rofi", "font_size", "Font size", f"{self.page_bases['rofi']['font_family']} at this size", 8, 18, " pt", writer)
        controls["width"] = self.config_slider(box, "rofi", "width", "Width", "How wide the window is", 400, 1600, " px", writer, step=10)
        return box

    def open_rofi(self):
        self.close()
        subprocess.Popen(["setsid", "-f", "rofi", "-show", "window"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).wait()

    def build_theme_page(self):
        box = self.page_box()
        box.pack_start(self.page_header(
            "Theme", "Colors for the bar, borders, notifications and lock screen. SUPER + TAB opens the picker.",
            (("Open picker", "arrow-top-right-on-square", True, self.open_theme_picker),),
        ), False, False, 0)
        self.section(box, "Themes", "Pick one and everything recolors at once.")
        flow = Gtk.FlowBox()
        flow.set_selection_mode(Gtk.SelectionMode.NONE)
        flow.set_homogeneous(True)
        flow.set_min_children_per_line(4)
        flow.set_max_children_per_line(4)
        flow.set_column_spacing(8)
        flow.set_row_spacing(8)
        flow.set_margin_top(4)
        for name, palette in self.state["themes"]:
            card = add_class(Gtk.Button(), "preview-card")
            card.set_relief(Gtk.ReliefStyle.NONE)
            overlay = Gtk.Overlay()
            inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            inner.pack_start(ThemePreview(palette), False, False, 0)
            inner.pack_start(add_class(Gtk.Label(label=theme_title(name), xalign=0), "card-name"), False, False, 0)
            overlay.add(inner)
            badge = add_class(Gtk.Box(), "check-badge")
            badge.add(self.icon("check", 12, on_light=True))
            badge.set_halign(Gtk.Align.END)
            badge.set_valign(Gtk.Align.END)
            badge.set_no_show_all(True)
            overlay.add_overlay(badge)
            card.add(overlay)
            card.connect("clicked", lambda _card, theme=name: self.apply_theme(theme))
            flow.add(card)
            self.theme_cards[name] = (card, badge)
        if not self.state["themes"]:
            self.row(box, "No themes found", str(CONFIG_DIR / "kewlrice" / "themes"), None)
        box.pack_start(flow, False, False, 0)
        self.mark_theme(self.state["current_theme"])
        return box

    def mark_theme(self, current):
        if self.theme_value_label is not None:
            self.theme_value_label.set_label(theme_title(current))
        for name, (card, badge) in self.theme_cards.items():
            set_class(card, "selected", name == current)
            badge.set_visible(name == current)

    def apply_theme(self, name):
        previous = self.state["current_theme"]
        self.mark_theme(name)
        self.show_status(f"Applying {name}…")

        def done(error):
            if error is not None:
                self.mark_theme(previous)

        self.submit(lambda: run_command([sys.executable, str(THEME_SWITCH), name], timeout=60), f"Theme {name} applied", done)

    def watch_theme(self):
        import theme_switch
        self.theme_state_name = theme_switch.STATE_FILE.name
        directory = Gio.File.new_for_path(str(theme_switch.STATE_FILE.parent))
        self.theme_monitor = directory.monitor_directory(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.theme_monitor.connect("changed", self.on_theme_state_changed)

    def on_theme_state_changed(self, _monitor, changed_file, other_file, _event):
        names = {file.get_basename() for file in (changed_file, other_file) if file is not None}
        if self.theme_state_name in names:
            self.debounce("theme:state", SLIDER_DEBOUNCE_MILLISECONDS, self.reload_theme_state)

    def reload_theme_state(self):
        future = self.executor.submit(read_theme_state)
        future.add_done_callback(lambda finished: GLib.idle_add(self.apply_theme_state, finished))

    def apply_theme_state(self, future):
        if future.exception() is not None:
            return False
        current, palette = future.result()
        self.state["current_theme"] = current
        self.mark_theme(current)
        if palette != self.palette:
            self.palette = palette
            self.provider.load_from_data(stylesheet(self.palette).encode())
            self.repaint_icons()
            self.window.queue_draw()
        return False

    def open_theme_picker(self):
        self.close()
        subprocess.Popen(["setsid", "-f", sys.executable, str(THEME_SWITCH), "--menu"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).wait()

    def build_notifications_page(self):
        box = self.page_box()
        controls = {}
        box.pack_start(self.page_header(
            "Notifications", "Pop-ups from mako. Send a test to see your changes.",
            (
                ("Send test", "paper-airplane", True, self.send_test_notification),
                ("Reset", "arrow-path", False, lambda: self.reset_page("mako", write_mako, controls)),
            ),
        ), False, False, 0)
        if self.missing_page(box, "mako", MAKO_CONFIG):
            return box
        self.section(box, "Pop-ups", "Where they show up and how long they stay. Slide to 0 to keep them until clicked.")

        def timeout_label(value):
            return "Never" if value == 0 else f"{value} s"

        def timeout_changed(value, label):
            label.set_label(timeout_label(value))
            self.page_overrides.setdefault("mako", {})["timeout"] = value
            overrides = dict(self.page_overrides["mako"])
            self.debounce("mako:timeout", SLIDER_DEBOUNCE_MILLISECONDS, lambda: self.submit(lambda: write_mako(overrides)))

        timeout = self.page_value("mako", "timeout")
        controls["timeout"] = self.slider(timeout, 0, 30, 1, timeout_label, timeout_changed)
        self.row(box, "Hide after", "How long a pop-up stays on screen", controls["timeout"])

        def anchor_changed(value):
            self.page_overrides.setdefault("mako", {})["anchor"] = value
            overrides = dict(self.page_overrides["mako"])
            self.submit(lambda: write_mako(overrides))

        anchor = self.page_value("mako", "anchor")
        options = list(MAKO_ANCHORS)
        if anchor not in dict(options):
            options.append((anchor, anchor.replace("-", " ").capitalize()))
        controls["anchor"] = Segmented(options, anchor, anchor_changed)
        self.row(box, "Position", "Corner of the screen", controls["anchor"])
        controls["width"] = self.config_slider(box, "mako", "width", "Width", "How wide each pop-up is", 200, 600, " px", write_mako, step=10)
        return box

    def send_test_notification(self):
        self.submit(lambda: run_command(["notify-send", "-a", "Rice Settings", "Rice Settings", "This is how notifications look now."]), "Test sent")

    def build_lock_page(self):
        box = self.page_box()
        box.pack_start(self.page_header(
            "Idle & Lockscreen", "Lock after a while away, or right now with SUPER + L.",
            (
                ("Lock now", "lock-closed", True, self.lock_now),
                ("Reset", "arrow-path", False, self.reset_lock_page),
            ),
        ), False, False, 0)
        self.section(box, "Idle", "What happens when you leave the computer. Slide to 0 for Never.")
        if not self.state["hypridle_installed"]:
            self.row(box, "hypridle is not installed", "Install it with: sudo pacman -S hypridle. Timers are saved and start working once it runs.", None)
        self.idle_controls = {}
        for key, title, subtitle, maximum in (
            ("lock_after", "Lock after", "Lock the screen when you have been away this long", 60),
            ("screen_off_after", "Turn screen off after", "Switch the display off when idle", 60),
            ("sleep_after", "Sleep after", "Suspend the computer when idle", 120),
        ):
            self.idle_controls[key] = self.idle_slider(box, key, title, subtitle, maximum)
        self.idle_controls["lock_before_sleep"] = self.switch(self.idle_values["lock_before_sleep"], lambda active: self.set_idle("lock_before_sleep", active))
        self.row(box, "Lock before sleep", "Always lock the screen before the computer sleeps", self.idle_controls["lock_before_sleep"])
        self.section(box, "Lock screen", "Changes show up the next time you lock.")
        manage = self.switch(self.settings["manage_lock_screen"], self.set_manage_lock)
        self.row(box, "Manage lock screen", "Off keeps your own hyprlock.conf untouched", manage)
        self.lock_widgets = {}
        self.lock_widgets["clock_style"] = self.lock_row(box, "Clock style", "Big, stacked hours over minutes, or small at the top",
            Segmented((("big", "Big"), ("stacked", "Stacked"), ("minimal", "Minimal")), self.lock_values["clock_style"], lambda value: self.set_lock("clock_style", value)))
        self.build_font_grid(box)
        for key, title, subtitle in (
            ("clock_24h", "24-hour clock", None),
            ("accent_clock", "Accent clock", "Color the clock with your Theme"),
            ("show_date", "Date", None),
            ("greeting", "Greeting", "Good morning / evening with your name"),
            ("profile_picture", "Profile picture", "Your avatar from Home"),
        ):
            self.lock_widgets[key] = self.lock_row(box, title, subtitle, self.switch(self.lock_values[key], lambda active, name=key: self.set_lock(name, active)))
        self.lock_widgets["password_field"] = self.lock_row(box, "Password field", None,
            Segmented((("pill", "Pill"), ("box", "Box"), ("line", "Line")), self.lock_values["password_field"], lambda value: self.set_lock("password_field", value)))
        self.lock_widgets["power_buttons"] = self.lock_row(box, "Power buttons", "Shut down, restart and suspend tiles in the session card",
            self.switch(self.lock_values["power_buttons"], lambda active: self.set_lock("power_buttons", active)))
        self.section(box, "Background", None)
        self.lock_widgets["background_source"] = self.lock_row(box, "Source", "Blurred screenshot, your wallpaper, or a plain color",
            Segmented((("screenshot", "Screenshot"), ("wallpaper", "Wallpaper"), ("color", "Color")), self.lock_values["background_source"], lambda value: self.set_lock("background_source", value)))
        blur = self.slider(self.lock_values["blur"], 0, 4, 1, str, lambda value, label: self.set_lock_slider("blur", value, label, str))
        self.lock_widgets["blur"] = self.lock_row(box, "Blur", None, blur)
        brightness_format = lambda value: f"{value:.2f}"
        brightness = self.slider(self.lock_values["brightness"], 0.1, 1.0, 0.01, brightness_format, lambda value, label: self.set_lock_slider("brightness", value, label, brightness_format), digits=2)
        self.lock_widgets["brightness"] = self.lock_row(box, "Brightness", "Lower makes the background darker", brightness)
        self.update_lock_sensitivity()
        return box

    def idle_slider(self, box, key, title, subtitle, maximum):
        def current(value):
            return "Never" if value == 0 else f"{value} min"

        def changed(value, label):
            label.set_label(current(value))
            self.set_idle(key, value, debounce=True)

        control = self.slider(self.idle_values[key], 0, maximum, 1, current, changed)
        self.row(box, title, subtitle, control)
        return control

    def set_idle(self, key, value, debounce=False):
        self.idle_values[key] = value
        values = dict(self.idle_values)
        if debounce:
            self.debounce(f"idle:{key}", SLIDER_DEBOUNCE_MILLISECONDS, lambda: self.submit(lambda: write_idle(values)))
        else:
            self.submit(lambda: write_idle(values))

    def lock_row(self, box, title, subtitle, control):
        row = self.row(box, title, subtitle, control)
        self.lock_controls.append(row)
        return control

    def update_lock_sensitivity(self):
        managed = self.settings["manage_lock_screen"]
        for row in self.lock_controls:
            row.set_sensitive(managed)
            set_class(row, "dimmed", not managed)
        for card in self.font_cards.values():
            card[0].set_sensitive(managed)

    def set_manage_lock(self, active):
        self.settings["manage_lock_screen"] = active
        self.update_lock_sensitivity()
        settings = dict(self.settings)
        lock_values = dict(self.lock_values)

        def task():
            write_settings(settings)
            if active:
                write_lock(lock_values, settings["display_name"])

        self.submit(task)

    def queue_lock_write(self, debounce=False):
        if not self.settings["manage_lock_screen"]:
            return
        values = dict(self.lock_values)
        name = self.settings["display_name"]
        if debounce:
            self.debounce("lock:write", SLIDER_DEBOUNCE_MILLISECONDS, lambda: self.submit(lambda: write_lock(values, name)))
        else:
            self.submit(lambda: write_lock(values, name))

    def set_lock(self, key, value):
        self.lock_values[key] = value
        self.queue_lock_write()

    def set_lock_slider(self, key, value, label, format_value):
        label.set_label(format_value(value))
        self.lock_values[key] = value
        self.queue_lock_write(debounce=True)

    def build_font_grid(self, box):
        card_row = add_class(Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8), "row-card")
        card_row.pack_start(add_class(Gtk.Label(label="Clock font", xalign=0), "row-title"), False, False, 0)
        subtitle = add_class(Gtk.Label(label="The clock stays white and grey. Fonts that are not here yet download when you pick them.", xalign=0), "row-subtitle")
        subtitle.set_line_wrap(True)
        card_row.pack_start(subtitle, False, False, 0)
        flow = Gtk.FlowBox()
        flow.set_selection_mode(Gtk.SelectionMode.NONE)
        flow.set_homogeneous(True)
        flow.set_min_children_per_line(4)
        flow.set_max_children_per_line(4)
        flow.set_column_spacing(8)
        flow.set_row_spacing(8)
        for label, family, _ in CLOCK_FONTS:
            card = add_class(Gtk.Button(), "preview-card")
            card.set_relief(Gtk.ReliefStyle.NONE)
            inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
            preview = Gtk.Label()
            preview.set_markup(
                f'<span font_family="{family}" weight="bold" size="26000">'
                f'<span foreground="{self.palette["foreground"]}">18</span><span foreground="{muted_color(self.palette)}">:36</span></span>'
            )
            inner.pack_start(preview, False, False, 0)
            name_line = Gtk.Box(spacing=6)
            name_line.set_halign(Gtk.Align.CENTER)
            spinner = Gtk.Spinner()
            spinner.set_no_show_all(True)
            name_line.pack_start(spinner, False, False, 0)
            name_line.pack_start(add_class(Gtk.Label(label=label), "card-name"), False, False, 0)
            inner.pack_start(name_line, False, False, 0)
            card.add(inner)
            card.connect("clicked", lambda _card, font=label: self.pick_font(font))
            flow.add(card)
            self.font_cards[label] = (card, spinner)
        card_row.pack_start(flow, False, False, 0)
        self.add_to_group(self.current_group(box), card_row)
        self.lock_controls.append(card_row)
        self.mark_font(self.lock_values["clock_font"])

    def mark_font(self, selected):
        for label, (card, _) in self.font_cards.items():
            set_class(card, "selected", label == selected)

    def pick_font(self, label):
        if label in self.downloading_fonts or label == self.lock_values["clock_font"]:
            return
        entry = next(item for item in CLOCK_FONTS if item[0] == label)
        _, family, query = entry
        previous = self.lock_values["clock_font"]
        self.mark_font(label)
        if query is None or family in self.installed_fonts:
            self.set_lock("clock_font", label)
            return
        card, spinner = self.font_cards[label]
        spinner.show()
        spinner.start()
        self.downloading_fonts.add(label)
        self.show_status(f"Downloading {label}…")

        def worker():
            try:
                download_font(label, family, query)
                error = None
            except (SettingsError, OSError) as failure:
                error = failure
            GLib.idle_add(self.font_ready, label, family, previous, error)

        threading.Thread(target=worker, daemon=True).start()

    def font_ready(self, label, family, previous, error):
        self.downloading_fonts.discard(label)
        if self.closing:
            return False
        card, spinner = self.font_cards[label]
        spinner.stop()
        spinner.hide()
        if error is not None:
            self.mark_font(self.lock_values["clock_font"] if self.lock_values["clock_font"] != label else previous)
            self.show_status(str(error), error=True)
            return False
        self.installed_fonts.add(family)
        self.mark_font(label)
        self.set_lock("clock_font", label)
        return False

    def reset_lock_page(self):
        self.lock_values = dict(LOCK_DEFAULTS)
        self.idle_values = dict(IDLE_DEFAULTS)
        for key, control in self.idle_controls.items():
            if isinstance(control, PillSwitch):
                control.set_active(self.idle_values[key], animate=True)
            else:
                control.scale.set_value(self.idle_values[key])
        for key, control in self.lock_widgets.items():
            if isinstance(control, PillSwitch):
                control.set_active(self.lock_values[key], animate=True)
            elif isinstance(control, Segmented):
                control.set_selected(self.lock_values[key])
            else:
                control.scale.set_value(self.lock_values[key])
        self.mark_font(self.lock_values["clock_font"])
        for key in [key for key in self.debounce_actions if key.startswith(("idle:", "lock:"))]:
            self.debounce_actions.pop(key, None)
            source = self.debounce_sources.pop(key, None)
            if source:
                GLib.source_remove(source)
        idle_values = dict(self.idle_values)
        lock_values = dict(self.lock_values)
        managed = self.settings["manage_lock_screen"]
        name = self.settings["display_name"]

        def task():
            if managed:
                write_lock(lock_values, name)
            write_idle(idle_values)

        self.submit(task, "Reset")

    def lock_now(self):
        self.close()
        subprocess.Popen(["setsid", "-f", str(LOCK_SCRIPT)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).wait()

    def on_key(self, _widget, event):
        keyval = event.keyval
        control = bool(event.state & Gdk.ModifierType.CONTROL_MASK)
        if keyval == Gdk.KEY_Escape:
            self.close()
            return True
        if keyval in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab, Gdk.KEY_Up, Gdk.KEY_Down, Gdk.KEY_Left, Gdk.KEY_Right):
            self.set_keyboard_navigation(True)
        if control and keyval in (Gdk.KEY_Tab, Gdk.KEY_Page_Down, Gdk.KEY_ISO_Left_Tab, Gdk.KEY_Page_Up):
            backwards = keyval in (Gdk.KEY_ISO_Left_Tab, Gdk.KEY_Page_Up) or bool(event.state & Gdk.ModifierType.SHIFT_MASK)
            keys = [key for key, _, _ in NAV_ENTRIES]
            index = keys.index(self.current_page)
            self.select_page(keys[(index + (-1 if backwards else 1)) % len(keys)])
            return True
        if isinstance(self.window.get_focus(), Gtk.Entry):
            return False
        adjustment = self.stack.get_visible_child().get_vadjustment()
        page_step = adjustment.get_page_size() * 0.85
        targets = {
            Gdk.KEY_Page_Down: adjustment.get_value() + page_step,
            Gdk.KEY_Page_Up: adjustment.get_value() - page_step,
            Gdk.KEY_Home: adjustment.get_lower(),
            Gdk.KEY_End: adjustment.get_upper(),
        }
        if keyval in targets:
            adjustment.set_value(max(adjustment.get_lower(), min(targets[keyval], adjustment.get_upper() - adjustment.get_page_size())))
            return True
        return False

    def set_keyboard_navigation(self, enabled):
        set_class(self.panel, "keyboard-navigation", enabled)

    def fade(self, target, on_finished=None):
        if self.fade_tick is not None:
            self.panel.remove_tick_callback(self.fade_tick)
            self.fade_tick = None
        if not Gtk.Settings.get_default().get_property("gtk-enable-animations"):
            self.panel.set_opacity(target)
            if on_finished:
                on_finished()
            return
        origin = self.panel.get_opacity()
        start = {"time": None}

        def tick(_widget, clock):
            now = clock.get_frame_time()
            if start["time"] is None:
                start["time"] = now
            progress = min(1.0, (now - start["time"]) / (FADE_MILLISECONDS * 1000))
            eased = 1 - (1 - progress) ** 3
            self.panel.set_opacity(origin + (target - origin) * eased)
            if progress >= 1.0:
                self.fade_tick = None
                if on_finished:
                    on_finished()
                return GLib.SOURCE_REMOVE
            return GLib.SOURCE_CONTINUE

        self.fade_tick = self.panel.add_tick_callback(tick)

    def close(self):
        if self.closing:
            return
        self.closing = True
        self.flush_debounces()
        if self.status_source:
            GLib.source_remove(self.status_source)
            self.status_source = None
        play_sound("app-close.mp3")
        self.fade(0.0, Gtk.main_quit)
        GLib.timeout_add(FADE_MILLISECONDS + 120, lambda: Gtk.main_quit() or False)

    def run(self):
        self.window.show_all()
        self.window.set_focus(None)
        self.select_page(self.initial_page)
        self.watch_theme()
        GLib.idle_add(self.scroll_pages_to_top)
        play_sound("app-open.mp3")
        self.fade(1.0)
        unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, lambda: self.close() or False)
        unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGINT, lambda: self.close() or False)
        Gtk.main()
        self.window.destroy()
        self.executor.shutdown(wait=True)


def is_rice_settings(pid):
    try:
        return Path(__file__).name.encode() in Path(f"/proc/{pid}/cmdline").read_bytes()
    except OSError:
        return False


def close_running_panel():
    try:
        pid = int(PID_FILE.read_text().strip())
    except (OSError, ValueError):
        return False
    if pid == os.getpid() or not is_rice_settings(pid):
        PID_FILE.unlink(missing_ok=True)
        return False
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        PID_FILE.unlink(missing_ok=True)
        return False
    except PermissionError:
        return False
    return True


def requested_page(arguments):
    if len(arguments) == 2 and arguments[0] == "--page":
        return arguments[1]
    return "home"


def main():
    if close_running_panel():
        return 0
    PID_FILE.write_text(str(os.getpid()))
    try:
        result = {}

        def loader():
            try:
                result["state"] = load_everything()
            except Exception as error:
                result["state"] = error
            GLib.idle_add(lambda: Gtk.main_quit() or False)

        threading.Thread(target=loader, daemon=True).start()
        Gtk.main()
        state = result.get("state")
        if state is None or isinstance(state, Exception):
            print(f"rice-settings: {state}", file=sys.stderr)
            return 1
        RiceSettings(state, requested_page(sys.argv[1:])).run()
    finally:
        try:
            if PID_FILE.read_text().strip() == str(os.getpid()):
                PID_FILE.unlink()
        except OSError:
            pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
