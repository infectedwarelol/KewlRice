#!/usr/bin/env python3
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".config" / "hypr" / "lock"))
from lock_info import weather_data, weather_icon_name


def main():
    data = weather_data()
    if not data:
        print(json.dumps({"text": "", "class": "unavailable", "tooltip": "Weather unavailable"}))
        return
    current = data["current_condition"][0]
    tooltip = f"{current['weatherDesc'][0]['value']}, feels like {current['FeelsLikeC']}°  ·  Humidity {current['humidity']}%"
    if "icon" in sys.argv[1:]:
        print(json.dumps({"text": " ", "class": weather_icon_name(current.get("weatherCode")), "tooltip": tooltip}))
        return
    text = f"{current['temp_C']}°"
    print(json.dumps({"text": text, "tooltip": tooltip}))


if __name__ == "__main__":
    main()
