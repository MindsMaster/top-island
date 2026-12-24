"""裁中文字体 用法 font.py NotoSansSC-VF.ttf kTGHZ2013.txt

字体取自 notofonts/noto-cjk 的 Sans/Variable/TTF/Subset
字表取自 mozillazg/pinyin-data 即通用规范汉字表"""
import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.ttLib.removeOverlaps import removeOverlaps
from fontTools.varLib import instancer

FONT, TABLE = sys.argv[1:]
OUT = Path(__file__).parents[1] / "crates/island-ui/assets/fonts"
WEIGHTS = {"Regular": 400, "Medium": 500, "SemiBold": 600}
SIGNS = [(0x20, 0x7F), (0xA0, 0x100), (0x2010, 0x2040), (0x3000, 0x3100), (0x31F0, 0x3200), (0xFF00, 0xFFF0)]


def coded(codec, first, last):
    for high in range(first, last):
        for low in range(0x40, 0xFF):
            yield from bytes([high, low]).decode(codec, "ignore")


table = Path(TABLE).read_text("utf-8")
chars = {int(code, 16) for code in re.findall(r"^U\+([0-9A-F]+)", table, re.M)}
chars.update(map(ord, coded("gb2312", 0xA1, 0xF8)))
chars.update(map(ord, coded("big5", 0xA1, 0xC7)))
chars.update(code for span in SIGNS for code in range(*span))

for name, weight in WEIGHTS.items():
    font = instancer.instantiateVariableFont(TTFont(FONT), {"wght": weight})
    options = subset.Options(hinting=False, layout_features=["kern", "locl"], name_IDs=["*"], notdef_outline=True)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=chars)
    subsetter.subset(font)
    # DirectWrite 会漏画重叠的笔画
    removeOverlaps(font)
    font["OS/2"].usWeightClass = weight
    # 各字重都是自己小族里的常规体
    font["OS/2"].fsSelection |= 0x40
    names = font["name"]
    family = "Noto Sans SC" if weight == 400 else f"Noto Sans SC {name}"
    fresh = {1: family, 2: "Regular", 3: f"NotoSansSC-{name}-TopIsland", 4: f"Noto Sans SC {name}"}
    fresh[6] = f"NotoSansSC-{name}"
    if weight != 400:
        fresh |= {16: "Noto Sans SC", 17: name}
    names.names = [r for r in names.names if r.nameID not in {*fresh, 16, 17, 25}]
    for key, text in fresh.items():
        names.setName(text, key, 3, 1, 0x409)
    font.save(OUT / f"NotoSansSC-{name}.ttf")
