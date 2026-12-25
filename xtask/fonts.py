#!/usr/bin/env python3
# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only

"""Makes the fonts of the page. They only have the characters that it needs, so they stay small.

A browser loads the ones for Japanese and Chinese only when someone reads the page in that language. Run
this after changing crates/tz-web/src/words.rs:

    pip install fonttools brotli
    xtask/fonts.py FOLDER

FOLDER has the whole fonts, all from https://github.com/google/fonts/tree/main/ofl:
MochiyPopOne-Regular.ttf, MPLUSRounded1c-Medium.ttf, MPLUSRounded1c-ExtraBold.ttf and
ZCOOLKuaiLe-Regular.ttf. With `--check` in place of FOLDER, it only tells what is missing.
"""

import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).parent.parent
FONTS = ROOT / "web/fonts"
WORDS = ROOT / "crates/tz-web/src/words.rs"
LATIN, JAPANESE, CHINESE = 0, 2, 3
# What the languages of Western Europe need.
WESTERN = [*range(0x20, 0x7F), *range(0xA0, 0x100), *map(ord, "ıŒœˆ˜–—‘’‚“”„•…′″‹›⁄€™↑↓−∕")]
# The buttons for the languages are on every page.
NAMES = [*map(ord, "日本語中文")]

# Which whole font a small one comes from, and what it has to show.
SMALL = {
    "mochiy-pop-one": ("MochiyPopOne-Regular.ttf", LATIN),
    "mochiy-pop-one-ja": ("MochiyPopOne-Regular.ttf", JAPANESE),
    "m-plus-rounded-500": ("MPLUSRounded1c-Medium.ttf", LATIN),
    "m-plus-rounded-800": ("MPLUSRounded1c-ExtraBold.ttf", LATIN),
    "m-plus-rounded-ja-500": ("MPLUSRounded1c-Medium.ttf", JAPANESE),
    "m-plus-rounded-ja-800": ("MPLUSRounded1c-ExtraBold.ttf", JAPANESE),
    "zcool-kuaile-zh": ("ZCOOLKuaiLe-Regular.ttf", CHINESE),
}


def characters(language: int) -> set[int]:
    """What a font needs. The ones for Japanese and Chinese leave out what the Latin ones have."""
    text = r'"((?:[^"\\]|\\.)*)"'
    lines = re.findall(rf"^    \[{text}, {text}, {text}, {text}\],$", WORDS.read_text("utf-8"), re.M)
    assert len(lines) > 300, "words.rs looks different now"
    if language != LATIN:
        # In the file, "\u{200b}" is a place where a line may end. It looks like nothing.
        return {ord(letter) for line in lines for letter in line[language]} - set(WESTERN)
    spanish = {ord(letter) for line in lines for letter in line[0] + line[1]}
    return {*WESTERN, *NAMES, *spanish}


def main() -> None:
    [place] = sys.argv[1:]
    complete = True
    for name, (whole, language) in SMALL.items():
        wanted, file = characters(language), FONTS / f"{name}.woff2"
        if place == "--check":
            missing = wanted - set(TTFont(file).getBestCmap())
            if missing:
                complete = False
                print(f"{file.name} doesn't have", "".join(map(chr, sorted(missing))))
            continue
        # Windows draws small Latin letters better with the hints. For the others, they are too much.
        options = subset.Options(flavor="woff2", hinting=language == LATIN)
        options.layout_features = ["palt", "kern", "ccmp", "liga", "mark", "mkmk"]
        options.drop_tables += ["vhea", "vmtx", "VORG", "DSIG"]
        font = subset.load_font(Path(place) / whole, options)
        maker = subset.Subsetter(options)
        maker.populate(unicodes=wanted)
        maker.subset(font)
        subset.save_font(font, file, options)
        print(f"{file.name}: {len(wanted)} characters, {file.stat().st_size // 1024} KB")
    sys.exit(0 if complete else 1)


if __name__ == "__main__":
    main()
