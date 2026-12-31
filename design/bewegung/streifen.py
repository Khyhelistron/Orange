"""Puts the pictures of a folder side by side, with the time in ms above each: python streifen.py folder out.png columns ms-per-picture"""
import pathlib, sys
from PIL import Image, ImageDraw, ImageFont
folder, out, cols, ms = sys.argv[1], sys.argv[2], int(sys.argv[3]), float(sys.argv[4])
pics = [Image.open(p).convert("RGB") for p in sorted(pathlib.Path(folder).glob("*.png"))]; w, h = pics[0].size
s = Image.new("RGB", (cols * (w + 3), -(-len(pics) // cols) * (h + 3)), "#888"); d = ImageDraw.Draw(s); f = ImageFont.truetype("C:/Windows/Fonts/consola.ttf", 14)
for i, p in enumerate(pics):
    x, y = i % cols * (w + 3), i // cols * (h + 3); s.paste(p, (x, y)); d.text((x + 4, y + 2), str(round(i * ms)), fill="#d03", font=f)
s.save(out)
