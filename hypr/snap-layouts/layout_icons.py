import os
import sys

ICON_DIR = os.path.join(os.environ.get("XDG_CACHE_HOME", os.path.expanduser("~/.cache")), "snap-layouts")
THEME_SWITCH_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "theme-switch")
WIDTH, HEIGHT, PAD, GAP = 160, 100, 6, 6
FALLBACK_ZONE_COLORS = ("#4a6380", "#ffffff")


def zone_colors():
    try:
        sys.path.insert(0, THEME_SWITCH_DIR)
        import theme_switch
        _, palette = theme_switch.load_palette(theme_switch.current_theme() or theme_switch.DEFAULT_THEME)
        fill = palette["primary"]
        text = max((palette["foreground"], palette["background"]), key=lambda color: theme_switch.contrast_ratio(color, fill))
        return fill, text
    except Exception:
        return FALLBACK_ZONE_COLORS


def zone_rect(zone):
    _, x, y, w, h = zone
    inner_w, inner_h = WIDTH - 2 * PAD, HEIGHT - 2 * PAD
    return (
        PAD + x * inner_w + GAP / 2,
        PAD + y * inner_h + GAP / 2,
        w * inner_w - GAP,
        h * inner_h - GAP,
    )


def draw(zones, fill, text):
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}">']
    for number, zone in enumerate(zones, start=1):
        x, y, w, h = zone_rect(zone)
        parts.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="5" fill="{fill}"/>')
        parts.append(
            f'<text x="{x + w / 2:.1f}" y="{y + h / 2 + 6:.1f}" font-family="Noto Sans" font-size="17" '
            f'font-weight="bold" fill="{text}" text-anchor="middle">{number}</text>'
        )
    parts.append("</svg>")
    return "".join(parts)


def icon_path(layout_index, zones, colors=None):
    os.makedirs(ICON_DIR, exist_ok=True)
    path = os.path.join(ICON_DIR, f"layout-{layout_index}.svg")
    content = draw(zones, *(colors or zone_colors()))
    try:
        with open(path) as existing:
            unchanged = existing.read() == content
    except OSError:
        unchanged = False
    if not unchanged:
        with open(path, "w") as icon_file:
            icon_file.write(content)
    return path
