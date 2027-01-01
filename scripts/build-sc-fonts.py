#!/usr/bin/env python3
"""Build the bundled Simplified Chinese faces (src/assets/fonts).

    pip install fonttools
    scripts/build-sc-fonts.py DIR

DIR holds these files of https://github.com/notofonts/noto-cjk:
Sans/SubsetOTF/SC/NotoSansSC-{Regular,Bold}.otf,
Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Regular.otf and
Sans/OTF/TraditionalChinese/NotoSansCJKtc-Regular.otf.

NotoSansSC-*.otf gets the GB2312 hanzi that the bundled Noto Sans TC lacks,
those that Simplified Chinese draws in another shape, and the stops it sets in
the corner. RmdvCJKPunctSC-*.ttf is RmdvCJKPunct with those stops, half-width.
"""

import sys
from pathlib import Path

from fontTools import subset
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
FONTS = ROOT / "src/assets/fonts"
STOPS = "，。、．；：？！"
SQUEEZED = "，。、．"


def cmap(path):
    return TTFont(path).getBestCmap()


def halt(font, glyph):
    """(x placement, x advance) that the `halt` feature adds to `glyph`."""
    gpos = font["GPOS"].table
    for record in gpos.FeatureList.FeatureRecord:
        if record.FeatureTag != "halt":
            continue
        for index in record.Feature.LookupListIndex:
            for table in gpos.LookupList.Lookup[index].SubTable:
                table = getattr(table, "ExtSubTable", table)
                if glyph not in table.Coverage.glyphs:
                    continue
                at = table.Coverage.glyphs.index(glyph)
                value = table.Value if table.Format == 1 else table.Value[at]
                return getattr(value, "XPlacement", 0), value.XAdvance
    raise SystemExit(f"no halt value for {glyph}")


def main():
    source = Path(sys.argv[1])
    tc = set(cmap(FONTS / "NotoSansTC-Regular.ttf"))
    sc_forms = cmap(source / "NotoSansCJKsc-Regular.otf")
    tc_forms = cmap(source / "NotoSansCJKtc-Regular.otf")
    gb2312 = (ROOT / "tests/fixtures/gb2312-hanzi.txt").read_text("utf-8").strip()
    # The two full fonts share their glyphs, so another name is another shape.
    wanted = [
        ord(c)
        for c in gb2312 + STOPS
        if ord(c) not in tc or sc_forms[ord(c)] != tc_forms[ord(c)]
    ]
    for weight in ("Regular", "Bold"):
        full = source / f"NotoSansSC-{weight}.otf"
        options = subset.Options(hinting=False, notdef_outline=True)
        font = TTFont(full)
        subsetter = subset.Subsetter(options)
        subsetter.populate(unicodes=wanted)
        subsetter.subset(font)
        font.save(FONTS / f"NotoSansSC-{weight}.otf")

        font = TTFont(full)
        glyphs, names = font.getGlyphSet(), font.getBestCmap()
        punct = TTFont(FONTS / f"RmdvCJKPunct-{weight}.ttf")
        for c in SQUEEZED:
            name, target = names[ord(c)], punct.getBestCmap()[ord(c)]
            shift, narrower = halt(font, name)
            pen = TTGlyphPen(None)
            quadratic = Cu2QuPen(pen, 1.0, reverse_direction=True)
            glyphs[name].draw(TransformPen(quadratic, (1, 0, 0, 1, shift, 0)))
            glyph = pen.glyph()
            punct["glyf"][target] = glyph
            glyph.recalcBounds(punct["glyf"])
            punct["hmtx"][target] = (glyphs[name].width + narrower, glyph.xMin)
        for record in punct["name"].names:
            text = str(record)
            for old, new in (("rmdv CJK Punct", "rmdv CJK Punct SC"), ("rmdvCJKPunct", "rmdvCJKPunctSC")):
                text = text.replace(old, new)
            record.string = text
        punct.save(FONTS / f"RmdvCJKPunctSC-{weight}.ttf")
    print(len(wanted), "characters in the Simplified face")


main()
