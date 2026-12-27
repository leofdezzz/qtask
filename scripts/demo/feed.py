#!/usr/bin/env python3
"""Pretends to be a PC connected to a panel: invented figures for the images of the README.

Usage: feed.py ADDRESS [NAME] [--leak]
With --leak, firefox takes the memory little by little, until there is a warning.
"""

import json
import math
import random
import sys
import time
import urllib.request

GB = 1024**3
url, key = sys.argv[1].split("/#")
options = sys.argv[2:]
leaking = "--leak" in options
name = next((option for option in options if not option.startswith("--")), "tower")
random.seed(7)


def wave(now, period, low, high, noise=0.0):
    middle, size = (low + high) / 2, (high - low) / 2
    return max(0.0, middle + size * math.sin(now / period * math.tau) + random.gauss(0, noise))


start = time.time()
while True:
    now = time.time() - start
    # A build every couple of minutes.
    building = (now % 110) > 62
    cpu = min(99.0, wave(now, 47, 58, 82, 5) if building else wave(now, 31, 7, 19, 2.5))
    gpu = min(99.0, wave(now, 140, 18, 64, 4))
    leak = min(17.0, now / 10) if leaking else 0  # GB
    snapshot = {
        "name": name,
        "os": "Linux 7.3 Arch Linux",
        "uptime": 277_000 + int(now),
        "processor": "AMD Ryzen 7 7700X",
        "cpu": cpu,
        "cores": [min(100.0, max(0.0, random.gauss(cpu, 13))) for _ in range(16)],
        "frequency": int(4300 + cpu * 9),
        "temperature": 41 + cpu * 0.36 + wave(now, 60, 0, 3),
        "memory": {"used": int((13.2 + leak + cpu / (110 if leaking else 22)) * GB), "total": 32 * GB},
        "swap": {"used": 0, "total": 8 * GB},
        "gpus": [
            {
                "name": "GeForce RTX 4070",
                "percent": gpu,
                "memory": {"used": int((3.1 + gpu / 30) * GB), "total": 12 * GB},
                "temperature": 44 + gpu / 4,
                "power": 34 + gpu * 1.6,
            }
        ],
        "disks": [
            {"mount": "/", "space": {"used": 612 * GB, "total": 931 * GB}},
            {"mount": "/home/media", "space": {"used": 1490 * GB, "total": 1863 * GB}},
        ],
        "read": int(wave(now, 23, 2e6, 9e6, 3e5) if building else wave(now, 23, 1e5, 6e5, 3e4)),
        "written": int(wave(now, 17, 8e6, 34e6, 1e6) if building else wave(now, 17, 2e5, 9e5, 5e4)),
        "down": int(wave(now, 53, 9e5, 4.2e6, 2e5)),
        "up": int(wave(now, 37, 2e5, 7e5, 4e4)),
        "processes": [
            {"name": "rustc", "count": 9, "cpu": cpu * 0.72 if building else 0, "memory": int((2.6 if building else 0.1) * GB)},
            {"name": "firefox", "count": 14, "cpu": wave(now, 19, 1, 6), "memory": int((3.4 + leak) * GB)},
            {"name": "code", "count": 11, "cpu": wave(now, 29, 1, 4), "memory": int(1.9 * GB)},
            {"name": "blender", "count": 1, "cpu": wave(now, 41, 1, 3), "memory": int(2.2 * GB)},
            {"name": "spotify", "count": 5, "cpu": 0.7, "memory": int(0.4 * GB)},
            {"name": "postgres", "count": 8, "cpu": 0.3, "memory": int(0.3 * GB)},
            {"name": "Hyprland", "count": 1, "cpu": 0.9, "memory": int(0.2 * GB)},
            {"name": "pipewire", "count": 3, "cpu": 0.2, "memory": int(0.1 * GB)},
        ],
    }
    request = urllib.request.Request(
        f"{url}/api/machine",
        json.dumps(snapshot).encode(),
        {"X-Key": key, "Content-Type": "application/json"},
    )
    urllib.request.urlopen(request, timeout=5).read()
    time.sleep(2)
