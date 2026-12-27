#!/usr/bin/env python3
"""Records `qtask ui` as a GIF: types in a real terminal inside tmux and draws each frame.

Usage: record.py QTASK DATABASE OUTPUT.gif
Needs tmux, ffmpeg, Pillow and the JetBrains Mono font.
"""

import os
import subprocess
import sys
import tempfile
import time

from term import render

qtask, database, output = sys.argv[1:]
SERVER = ["tmux", "-L", "qtask-record"]


def tmux(*args):
    return subprocess.run([*SERVER, *args], capture_output=True, text=True, check=True).stdout


def script():
    """Pairs of what to press and how long to leave the result on screen, in seconds."""
    yield None, 1.4
    yield "a", 0.5
    for letter in "Call the bank friday at 16:00 ! @ho":
        yield letter, 0.055
    yield None, 1.0
    yield "Tab", 0.9
    yield "Enter", 1.8
    yield "g", 0.5
    yield "Space", 1.5
    yield "j", 0.4
    yield ">", 1.4
    yield "u", 1.3
    yield "/", 0.4
    for letter in "home":
        yield letter, 0.14
    yield None, 1.5
    yield "Escape", 1.2


command = f"env -u TMUX TERM=tmux-256color COLORTERM=truecolor QTASK_DB='{database}' '{qtask}' ui"
subprocess.run([*SERVER, "-f", "/dev/null", "new-session", "-d", "-x", "88", "-y", "24", command], check=True, env=os.environ)
try:
    time.sleep(1)
    with tempfile.TemporaryDirectory() as folder:
        frames = []
        for number, (key, seconds) in enumerate(script()):
            if key:
                literal = ["-l"] if len(key) == 1 else []
                tmux("send-keys", *literal, key)
                time.sleep(0.12)
            path = f"{folder}/{number:03}.png"
            render(tmux("capture-pane", "-e", "-p"), "qtask ui", 20).save(path)
            frames.append(f"file '{path}'\nduration {seconds}\n")
        # The last one has to be repeated for its duration to count.
        frames.append(f"file '{path}'\n")
        with open(f"{folder}/list.txt", "w", encoding="utf-8") as file:
            file.writelines(frames)
        palette = "split[a][b];[a]palettegen=max_colors=64:stats_mode=full[p];[b][p]paletteuse=dither=none"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", f"{folder}/list.txt",
             "-vf", palette, "-fps_mode", "vfr", output],
            check=True,
        )
finally:
    subprocess.run([*SERVER, "kill-server"], capture_output=True)
