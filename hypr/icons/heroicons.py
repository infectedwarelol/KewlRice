from functools import lru_cache
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, GLib, Gtk

ICON_DIRECTORY = Path(__file__).resolve().parent
SLASH_SUFFIX = "-slash"
SLASH_PATH = '<path stroke-linecap="round" stroke-linejoin="round" d="m3 3 18 18"/>'


def read_icon_sources():
    sources = {}
    for path in ICON_DIRECTORY.glob("*.svg"):
        try:
            sources[path.stem] = path.read_text()
        except OSError:
            continue
    return sources


def with_slash(source):
    return source.replace("</svg>", f"  {SLASH_PATH}\n</svg>", 1)


ICON_SOURCES = read_icon_sources()


def icon_path(name):
    return str(ICON_DIRECTORY / f"{name}.svg")


@lru_cache(maxsize=512)
def icon_pixbuf(name, size, color):
    source = ICON_SOURCES.get(name)
    if source is None and name.endswith(SLASH_SUFFIX) and name[:-len(SLASH_SUFFIX)] in ICON_SOURCES:
        source = with_slash(ICON_SOURCES[name[:-len(SLASH_SUFFIX)]])
    if source is None:
        return None
    markup = source.replace("currentColor", color).replace("<svg ", f'<svg width="{size}" height="{size}" ', 1)
    loader = GdkPixbuf.PixbufLoader.new_with_type("svg")
    try:
        loader.write(markup.encode())
        loader.close()
    except GLib.Error:
        return None
    return loader.get_pixbuf()


def rgba_to_hex(color):
    return "#{:02x}{:02x}{:02x}".format(*(round(channel * 255) for channel in (color.red, color.green, color.blue)))


def paint_themed_image(image):
    color = rgba_to_hex(image.get_style_context().get_color(image.get_state_flags()))
    pixbuf = icon_pixbuf(image.icon_name, image.icon_size, color)
    if pixbuf:
        image.set_from_pixbuf(pixbuf)


def set_themed_icon(image, name):
    if image.icon_name != name:
        image.icon_name = name
        paint_themed_image(image)


def themed_image(name, size):
    image = Gtk.Image()
    image.icon_name = name
    image.icon_size = size
    image.connect("style-updated", paint_themed_image)
    image.connect("state-flags-changed", lambda widget, _previous: paint_themed_image(widget))
    return image
