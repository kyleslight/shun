"""Run with fonttools and brotli after updating the web font dependency."""
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

root = Path(__file__).resolve().parent
source = root.parents[2] / "node_modules/@fontsource-variable/newsreader/files/newsreader-latin-wght-normal.woff2"
# Native font selection uses named faces and can round intermediate weights.
for weight in (520, 540):
    face = instantiateVariableFont(TTFont(source), {"wght": weight})
    face.flavor = None
    family = f"Shun Serif {weight}"
    names = face["name"]
    for key, value in {1: family, 2: "Regular", 3: family, 4: family, 6: family.replace(" ", ""), 16: family, 17: "Regular"}.items():
        names.removeNames(nameID=key)
        names.setName(value, key, 3, 1, 0x409)
    face.save(root / f"serif-{weight}.ttf")
