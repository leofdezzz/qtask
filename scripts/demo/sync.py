#!/usr/bin/env python3
"""Records the page and the panel at the same time: what is written in one appears in the other.

Usage: sync.py ADDRESS TMUX_SOCKET OUTPUT.gif [OUTPUT.mp4]
The panel is the one of demo.sh, in a tmux of 100x34 with that socket (`tmux -L`).
Needs tmux, ffmpeg, node, Chrome, Pillow and the JetBrains Mono font.
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image
from term import render

address, socket, *outputs = sys.argv[1:]
here = Path(__file__).parent
SCALE = 1.2
LINE = "Call the bank today at 17:00 @home"


def script():
    """Pairs of what to do in the page and how long to leave the result on screen, in seconds."""
    yield "document.querySelector('#line').focus()", 1.2
    for letter in LINE:
        yield (
            "const line = document.querySelector('#line');"
            f"line.value += {json.dumps(letter)}; line.dispatchEvent(new Event('input', {{ bubbles: true }}))"
        ), 0.07
    yield "", 1.3
    yield "document.querySelector('#add').requestSubmit()", 0.3
    yield "", 0.4
    yield "", 0.4
    yield "", 2.0
    # The button that starts the focus.
    yield "document.querySelector('#focus button.solid').click()", 0.3
    for _ in range(9):
        yield "", 0.35
    yield "", 1.5


def shots(folder, *list_of_shots):
    path = folder / "shots.json"
    path.write_text(json.dumps(list_of_shots))
    result = subprocess.run(["node", here / "shot.mjs", address, path], capture_output=True, text=True, check=True)
    return result.stdout


with tempfile.TemporaryDirectory() as name:
    folder = Path(name)
    scene = {"address": f"file://{here.resolve()}/devices.html", "width": 1600, "height": 816, "scale": SCALE}
    box = (
        "const r = document.querySelector('.%s .screen').getBoundingClientRect(), b = 14 - %d;"
        "return [r.x + b, r.y + b, r.width - 2 * b, r.height - 2 * b - 4]"
    )
    found = shots(
        folder,
        scene | {"file": str(folder / "back.png"), "steps": [
            "document.body.className = 'sync'; document.querySelector('.laptop').hidden = true;" + box % ("monitor", 0)]},
        scene | {"file": str(folder / "front.png"), "transparent": True, "steps": [
            "document.body.className = 'sync'; document.body.style.background = 'none';"
            "document.querySelector('.monitor').hidden = true;" + box % ("laptop", 2)]},
    )
    boxes = [json.loads(line.split(" ", 1)[1]) for line in found.splitlines()]
    page_box, panel_box = ([round(value * SCALE) for value in box] for box in boxes)

    steps, times = zip(*script())
    print(shots(folder, {
        "width": round(boxes[0][2]), "height": round(boxes[0][3]), "scale": SCALE, "steps": steps, "pause": 160,
        "frames": str(folder / "frame"), "beside": f"tmux -L {socket} capture-pane -e -p",
    }), end="")

    back, front = Image.open(folder / "back.png").convert("RGB"), Image.open(folder / "front.png")
    lines = []
    for number, seconds in enumerate(times):
        image = back.copy()
        page = Image.open(folder / f"frame{number:03}.png").convert("RGB")
        image.paste(page.resize(page_box[2:]), page_box[:2])
        image.paste(front, (0, 0), front)
        panel = render((folder / f"frame{number:03}.txt").read_text(), size=26, plain=True)
        image.paste(panel.resize(panel_box[2:], Image.Resampling.LANCZOS), panel_box[:2])
        image.save(folder / f"done{number:03}.png")
        lines.append(f"file 'done{number:03}.png'\nduration {seconds}\n")
    # The last one has to be repeated for its duration to count.
    lines.append(f"file 'done{number:03}.png'\n")
    (folder / "list.txt").write_text("".join(lines))

    gif = (
        "scale=1200:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=full[p];"
        "[b][p]paletteuse=dither=none:diff_mode=rectangle"
    )
    for output in outputs:
        options = ["-vf", gif, "-fps_mode", "vfr"] if output.endswith(".gif") else [
            "-vf", "fps=30,scale=trunc(iw/2)*2:trunc(ih/2)*2:out_color_matrix=bt709:out_range=tv",
            "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "iec61966-2-1", "-c:v", "libx264", "-crf", "20", "-preset", "slow",
            "-tune", "animation", "-pix_fmt", "yuv420p", "-movflags", "+faststart",
        ]
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0",
                        "-i", folder / "list.txt", *options, output], check=True)
