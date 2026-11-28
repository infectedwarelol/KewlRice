import os
import subprocess
import tempfile
from pathlib import Path

ICON_DIRECTORY = Path(__file__).resolve().parent
THEMED_DIRECTORY = ICON_DIRECTORY / "themed"
WAYBAR_DIRECTORY = THEMED_DIRECTORY / "waybar"
HYPRLOCK_DIRECTORY = THEMED_DIRECTORY / "hyprlock"
WAYBAR_ICON_SIZE = 16
MUTED_OPACITY = 0.55
WAYBAR_ROLES = {
    "foreground": ("foreground", 1.0),
    "muted": ("foreground", MUTED_OPACITY),
    "accent": ("accent", 1.0),
    "urgent": ("urgent", 1.0),
    "background": ("background", 1.0),
    "yellow": ("color3", 1.0),
    "red": ("color1", 1.0),
}
WAYBAR_ICONS = {
    "foreground": (
        "cog-6-tooth", "speaker-wave", "backward", "forward", "play", "eye-slash", "globe-alt", "wifi",
        "cpu-chip", "circle-stack", "fire", "battery-50",
    ),
    "muted": ("speaker-x-mark", "play"),
    "accent": ("pause", "sun", "cloud", "bolt", "battery-50"),
    "urgent": ("power", "signal-slash", "fire"),
    "background": ("eye",),
    "yellow": ("battery-50",),
    "red": ("battery-50",),
}
HYPRLOCK_PREFERRED_KEY = "primary"
HYPRLOCK_FALLBACK_KEY = "login_text"
HYPRLOCK_SURFACE_KEY = "login_glass"
MINIMUM_ICON_CONTRAST = 3.0
HYPRLOCK_ICONS = (
    ("computer-desktop", 18),
    ("power", 32),
    ("arrow-path", 32),
    ("moon", 32),
    ("sun", 32),
    ("cloud", 32),
    ("bolt", 32),
    ("cpu-chip", 36),
    ("fire", 36),
    ("circle-stack", 36),
    ("clock", 36),
)


def recolored_svg(name, color, opacity=1.0, size=None):
    source = (ICON_DIRECTORY / f"{name}.svg").read_text()
    attributes = ""
    if size:
        attributes += f'width="{size}" height="{size}" '
    if opacity < 1.0:
        attributes += f'stroke-opacity="{opacity}" '
    return source.replace("currentColor", color).replace("<svg ", f"<svg {attributes}", 1)


def relative_luminance(color):
    channels = [int(color.lstrip("#")[index:index + 2], 16) / 255 for index in (0, 2, 4)]
    red, green, blue = (channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4 for channel in channels)
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast_ratio(first, second):
    lighter, darker = sorted((relative_luminance(first), relative_luminance(second)), reverse=True)
    return (lighter + 0.05) / (darker + 0.05)


def hyprlock_icon_color(palette):
    surface = palette.get(HYPRLOCK_SURFACE_KEY, palette["background"])[:7]
    preferred = palette[HYPRLOCK_PREFERRED_KEY]
    if contrast_ratio(preferred, surface) >= MINIMUM_ICON_CONTRAST:
        return preferred
    return palette.get(HYPRLOCK_FALLBACK_KEY, palette["foreground"])


def write_if_changed(path, content):
    data = content.encode() if isinstance(content, str) else content
    try:
        if path.read_bytes() == data:
            return False
    except OSError:
        pass
    path.parent.mkdir(parents=True, exist_ok=True)
    handle, temporary = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
    try:
        with os.fdopen(handle, "wb") as output:
            output.write(data)
        os.chmod(temporary, 0o644)
        os.replace(temporary, path)
    except BaseException:
        Path(temporary).unlink(missing_ok=True)
        raise
    return True


def rasterize(svg_text, size):
    result = subprocess.run(
        ["rsvg-convert", "--width", str(size), "--height", str(size), "--format", "png"],
        input=svg_text.encode(), capture_output=True, timeout=10, check=True,
    )
    return result.stdout


def hyprlock_icon_path(name, size):
    return HYPRLOCK_DIRECTORY / f"{name}-{size}.png"


def build_icons(palette):
    changed = []
    for role, names in WAYBAR_ICONS.items():
        key, opacity = WAYBAR_ROLES[role]
        for name in names:
            path = WAYBAR_DIRECTORY / f"{name}-{role}.svg"
            if write_if_changed(path, recolored_svg(name, palette[key], opacity, WAYBAR_ICON_SIZE)):
                changed.append(path)
    hyprlock_color = hyprlock_icon_color(palette)
    for name, size in HYPRLOCK_ICONS:
        path = hyprlock_icon_path(name, size)
        if write_if_changed(path, rasterize(recolored_svg(name, hyprlock_color), size)):
            changed.append(path)
    return changed
