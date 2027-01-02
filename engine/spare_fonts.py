"""Cut the fonts that stand in for characters the main fonts lack: python3 -I spare_fonts.py FROM_FOLDER FONTS_FOLDER
FROM_FOLDER has NotoSansSC.ttf and NotoColorEmoji-gf.ttf of github.com/google/fonts."""
import sys, pathlib
from fontTools import subset
from fontTools.ttLib import TTFont
source, fonts = map(pathlib.Path, sys.argv[1:3])
known = set(TTFont(fonts / 'NotoSansKR.ttf').getBestCmap())
def pairs(codec, first, second):
    out = set()
    for a in first:
        for b in second:
            try: out.update(map(ord, bytes([a, b]).decode(codec)))
            except UnicodeDecodeError: pass
    return out
wanted = pairs('gb2312', range(0xa1, 0xf8), range(0xa1, 0xff)) | pairs('big5', range(0xa1, 0xfa), range(0x40, 0xff)) | pairs('shift_jis', range(0x81, 0xfc), range(0x40, 0xfd))
han = TTFont(source / 'NotoSansSC.ttf')
wanted = (wanted - known) & set(han.getBestCmap())
print('han characters added', len(wanted))
options = subset.Options(); options.layout_features = ['locl', 'vert', 'vrt2']; options.hinting = False; options.notdef_outline = True; options.name_IDs = ['*']
cut = subset.Subsetter(options); cut.populate(unicodes=wanted); cut.subset(han)
# It lacks what the Korean font has, so it must not pass for the whole Noto Sans SC.
for record in han['name'].names:
    if record.nameID in (1, 3, 4, 6, 16, 25): record.string = 'NotoSansSC-Spare' if record.nameID in (3, 6, 25) else 'Noto Sans SC Spare'
han.save(fonts / 'NotoSansSC-spare.ttf')
emoji = TTFont(source / 'NotoColorEmoji-gf.ttf')
print({t: emoji.reader.tables[t].length for t in emoji.reader.keys() if emoji.reader.tables[t].length > 50000})
if 'SVG ' in emoji: del emoji['SVG ']
emoji.save(fonts / 'NotoColorEmoji.ttf')
