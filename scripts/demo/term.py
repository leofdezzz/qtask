#!/usr/bin/env python3
"""Draws what `tmux capture-pane -e -p` prints as an image, with a window around it.

Usage: term.py CAPTURE.txt IMAGE.png [--title TEXT] [--size PIXELS] [--plain]
Needs Pillow and the JetBrains Mono font.
"""

import argparse
import re
import subprocess
import unicodedata

from PIL import Image, ImageDraw, ImageFont

# The colors of the web page, for everything to look like one product.
BACKGROUND, FOREGROUND, BAR = "#121924", "#e9edf3", "#1a2331"
NORMAL = ["#2b3647", "#ff8a73", "#5fd38d", "#ffcf1a", "#5aa7f5", "#c79bf2", "#ffcf1a", "#e9edf3"]
BRIGHT = ["#5c6878", "#ffa48f", "#86e3ab", "#ffdf66", "#8cc3fa", "#dbbdf8", "#ffdf66", "#ffffff"]


def font(weight, size):
    pattern = f"JetBrainsMono Nerd Font Mono:style={weight}"
    path = subprocess.run(["fc-match", "-f", "%{file}", pattern], capture_output=True, text=True, check=True)
    return ImageFont.truetype(path.stdout, size)


def mix(color, other, part):
    a, b = (tuple(int(value[i : i + 2], 16) for i in (1, 3, 5)) for value in (color, other))
    return "#" + "".join(f"{round(x * part + y * (1 - part)):02x}" for x, y in zip(a, b))


def indexed(number):
    if number < 16:
        return (NORMAL + BRIGHT)[number]
    if number >= 232:
        return "#" + f"{8 + (number - 232) * 10:02x}" * 3
    steps = [0, 95, 135, 175, 215, 255]
    number -= 16
    return "#" + "".join(f"{steps[value]:02x}" for value in (number // 36, number // 6 % 6, number % 6))


def cells(line, style):
    """Yields each letter with its style, which goes on from one line to the next."""
    for code, text in re.findall(r"\x1b\[([0-9;:]*)m|([^\x1b])", line):
        if text:
            yield text, dict(style)
            continue
        values = [int(value or 0) for value in re.split("[;:]", code or "0")]
        while values:
            value = values.pop(0)
            if value == 0:
                style.clear()
            elif value in (1, 2, 4, 7, 9):
                style[{1: "bold", 2: "dim", 4: "under", 7: "reverse", 9: "strike"}[value]] = True
            elif value == 22:
                style.pop("bold", None), style.pop("dim", None)
            elif value in (24, 27, 29):
                style.pop({24: "under", 27: "reverse", 29: "strike"}[value], None)
            elif value in (38, 48):
                name = "fg" if value == 38 else "bg"
                if values.pop(0) == 5:
                    style[name] = indexed(values.pop(0))
                else:
                    style[name] = "#" + "".join(f"{values.pop(0):02x}" for _ in range(3))
            elif value in (39, 49):
                style.pop("fg" if value == 39 else "bg", None)
            else:
                for base, name, colors in ((30, "fg", NORMAL), (40, "bg", NORMAL), (90, "fg", BRIGHT), (100, "bg", BRIGHT)):
                    if base <= value < base + 8:
                        style[name] = colors[value - base]


def draw_block(draw, letter, box, color):
    """Blocks and lines are drawn, so that they join without gaps."""
    left, top, right, bottom = box
    width, height = right - left, bottom - top
    middle_x, middle_y = left + width // 2, top + height // 2
    if "▁" <= letter <= "█":
        part = ord(letter) - 0x2580
        draw.rectangle((left, bottom - round(height * part / 8), right - 1, bottom - 1), fill=color)
    elif letter == "▀":
        draw.rectangle((left, top, right - 1, middle_y - 1), fill=color)
    elif letter in "─━│┃":
        thick = max(2, height // 11) if letter in "━┃" else max(1, height // 22)
        if letter in "─━":
            draw.rectangle((left, middle_y - thick // 2, right - 1, middle_y - thick // 2 + thick - 1), fill=color)
        else:
            draw.rectangle((middle_x - thick // 2, top, middle_x - thick // 2 + thick - 1, bottom - 1), fill=color)
    elif letter in "╭╮╰╯":
        thick, radius = max(1, height // 22), width // 2
        x = middle_x - thick // 2
        y = middle_y - thick // 2
        is_left, is_top = letter in "╭╰", letter in "╭╮"
        box_x = x if is_left else x + thick - 1 - 2 * radius
        box_y = y if is_top else y + thick - 1 - 2 * radius
        start = {"╭": 180, "╮": 270, "╯": 0, "╰": 90}[letter]
        draw.arc((box_x, box_y, box_x + 2 * radius, box_y + 2 * radius), start, start + 90, fill=color, width=thick)
        if is_top:
            draw.rectangle((x, y + radius, x + thick - 1, bottom - 1), fill=color)
        else:
            draw.rectangle((x, top, x + thick - 1, y + thick - 1 - radius), fill=color)
    else:
        return False
    return True


def render(text, title="", size=26, plain=False):
    """The image of a capture; `plain` leaves the window out."""
    lines = text.rstrip("\n").split("\n")
    fonts = {False: font("Regular", size), True: font("Bold", size)}
    width = round(fonts[False].getlength("0"))
    height = round(size * 1.32)
    style = {}
    rows = [list(cells(line, style)) for line in lines]
    columns = max(sum(1 + (unicodedata.east_asian_width(text) in "WF") for text, _ in row) for row in rows)
    margin, bar = (0, 0) if plain else (size, round(size * 1.7))
    image = Image.new("RGB", (columns * width + 2 * margin, len(rows) * height + 2 * margin + bar), BACKGROUND)
    draw = ImageDraw.Draw(image)
    if bar:
        draw.rectangle((0, 0, image.width, bar), fill=BAR)
        for index in range(3):
            x, y, radius = margin + index * size, bar // 2, size // 4
            draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill="#5c6878")
        draw.text((image.width // 2, bar // 2), title, font=fonts[False], fill="#98a5b6", anchor="mm")
    for number, row in enumerate(rows):
        x, y = margin, margin + bar + number * height
        for letter, look in row:
            fore, back = look.get("fg", FOREGROUND), look.get("bg", BACKGROUND)
            if look.get("reverse"):
                fore, back = back, fore
            if look.get("dim"):
                fore = mix(fore, back, 0.58)
            wide = width * (1 + (unicodedata.east_asian_width(letter) in "WF"))
            if back != BACKGROUND:
                draw.rectangle((x, y, x + wide - 1, y + height - 1), fill=back)
            if letter != " " and not draw_block(draw, letter, (x, y, x + wide, y + height), fore):
                draw.text((x, y + height * 0.76), letter, font=fonts[bool(look.get("bold"))], fill=fore, anchor="ls")
            x += wide
    return image


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("capture")
    parser.add_argument("image")
    parser.add_argument("--title", default="")
    parser.add_argument("--size", type=int, default=26)
    parser.add_argument("--plain", action="store_true", help="without the window")
    args = parser.parse_args()
    with open(args.capture, encoding="utf-8") as file:
        image = render(file.read(), args.title, args.size, args.plain)
    image.save(args.image, optimize=True)


if __name__ == "__main__":
    main()
