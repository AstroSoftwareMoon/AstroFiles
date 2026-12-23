"""Fills a folder with made-up files for the screenshots."""
import math, os, random, sys, time, zipfile, pathlib
from PIL import Image, ImageDraw, ImageFilter
root = pathlib.Path(sys.argv[1]); random.seed(4)
def put(rel, data=b"", size=None, days=0):
    if size and os.name == "nt": size = min(size, 300_000_000)  # no sparse files there
    f = root / rel; f.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(data, str): data = data.encode()
    with open(f, "wb") as h:
        h.write(data)
        if size: h.write(os.urandom(min(size, 200000)) ); h.truncate(max(size, len(data)))
    t = time.time() - days * 86400 - random.random() * 40000
    os.utime(f, (t, t))
def lerp(a, b, t): return tuple(int(x + (y - x) * t) for x, y in zip(a, b))
def scene(rel, sky, far, near, sun, seed, days, size=(1200, 800)):
    r = random.Random(seed); w, h = size
    im = Image.new("RGB", size); d = ImageDraw.Draw(im)
    for y in range(h): d.line([(0, y), (w, y)], fill=lerp(sky[0], sky[1], y / h))
    if sun:
        sx, sy, sr = int(w * sun[0]), int(h * sun[1]), sun[2]
        glow = Image.new("RGB", size); ImageDraw.Draw(glow).ellipse([sx-sr*2, sy-sr*2, sx+sr*2, sy+sr*2], fill=sun[3])
        glow = glow.filter(ImageFilter.GaussianBlur(sr)); im = Image.blend(im, Image.composite(Image.new("RGB", size, sun[3]), im, glow.convert("L")), .7)
        d = ImageDraw.Draw(im); d.ellipse([sx-sr, sy-sr, sx+sr, sy+sr], fill=sun[3])
    n = 5
    for k in range(n):
        t = k / (n - 1); base = h * (.5 + .1 * k); a, b, c = (r.random() * 6 for _ in range(3))
        amp = h * (.13 - .018 * k)
        pts = [(x, base + amp * (math.sin(x / w * 5 + a) * .5 + math.sin(x / w * 13 + b) * .28 + math.sin(x / w * 31 + c) * .1)) for x in range(0, w + 8, 8)]
        d.polygon(pts + [(w, h), (0, h)], fill=lerp(far, near, t))
    f = root / rel; f.parent.mkdir(parents=True, exist_ok=True); im.save(f, quality=88)
    t = time.time() - days * 86400; os.utime(f, (t, t))
P = "Pictures/Travel/"
scene(P+"Sunrise in the valley.jpg", [(255,170,120),(255,225,170)], (190,130,150), (60,40,80), (.7,.36,55,(255,245,210)), 1, 3)
scene(P+"Blue mountains.jpg", [(90,150,220),(205,230,250)], (150,185,220), (25,55,95), None, 2, 4)
scene(P+"Northern forest.jpg", [(170,205,210),(230,240,230)], (150,190,175), (18,60,50), None, 3, 9)
scene(P+"Desert at dusk.jpg", [(80,50,120),(255,140,100)], (230,120,90), (110,40,50), (.3,.44,45,(255,215,150)), 4, 12)
scene(P+"Moonlight.jpg", [(12,16,48),(50,60,120)], (45,55,105), (8,10,30), (.75,.22,34,(240,240,255)), 5, 15)
scene(P+"Green hills.jpg", [(120,190,240),(225,245,255)], (150,205,130), (35,105,45), (.2,.2,40,(255,250,220)), 6, 21)
scene(P+"Autumn.jpg", [(245,205,150),(255,235,205)], (230,160,90), (120,50,25), None, 7, 28)
scene(P+"Lavender.jpg", [(225,195,240),(255,235,240)], (185,150,215), (75,45,120), (.5,.33,42,(255,240,235)), 8, 33)
scene(P+"Coast.jpg", [(130,215,225),(240,250,245)], (110,195,205), (10,85,105), (.62,.25,38,(255,255,240)), 9, 41)
scene(P+"Portrait of a peak.jpg", [(60,90,150),(240,200,190)], (150,140,175), (35,30,60), None, 10, 44, (700, 1000))
scene("Pictures/Wallpaper.png", [(30,20,70),(150,80,160)], (120,70,150), (20,12,45), (.6,.4,60,(255,190,170)), 11, 60)
code = '''use std::collections::HashMap;

/// Counts how often each word appears.
pub fn count_words(text: &str) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let text = "one two two three three three";
    let mut words: Vec<_> = count_words(text).into_iter().collect();
    words.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    for (word, n) in words {
        println!("{word}: {n}"); // three: 3
    }
}
'''
D = "Documents/"
put(D+"Projects/word-count/src/main.rs", code, days=1)
put(D+"Projects/word-count/Cargo.toml", '[package]\nname = "word-count"\nversion = "0.1.0"\nedition = "2024"\n', days=1)
put(D+"Projects/word-count/README.md", "# word-count\n\nCounts words.\n", days=2)
put(D+"Projects/website/index.html", "<!-- Home -->\n<h1 class=\"title\">Hello</h1>\n", days=6)
put(D+"Projects/website/style.css", "body { margin: 0; color: #222; }\n", days=6)
for n, s, d in [("Annual report 2026.docx", 482133, 2), ("Budget.xlsx", 91240, 1), ("Contract.pdf", 1204511, 8), ("Invoice 2.pdf", 88120, 30), ("Invoice 10.pdf", 90233, 5), ("Presentation.pptx", 6240012, 11), ("Recipes.docx", 60211, 90)]:
    put(D+n, b"PK", s, d)
put(D+"Notes.txt", "Shopping list\n- Coffee\n- Bread\n- Oranges\n\nCall the dentist on Monday.\n", days=0)
put(D+"Letters/Letter to the bank.docx", b"PK", 31200, 70)
put("Documents/Taxes/2025/Return.pdf", b"%PDF", 702110, 200)
L = "Downloads/"
for n, s, d in [("Ubuntu 26.04.iso", 5_200_000_000, 20), ("Setup.exe", 84_500_000, 2), ("Interview.mp4", 742_000_000, 6), ("Concert.mkv", 1_900_000_000, 14), ("Song.flac", 38_000_000, 3), ("Podcast 41.mp3", 61_000_000, 1), ("Font pack.7z", 14_200_000, 16), ("Contract (1).pdf", 1204511, 8)]:
    put(L+n, b"x", s, d)
with zipfile.ZipFile(root / L / "Photos.zip", "w") as z:
    for f in sorted((root / P).glob("*.jpg"))[:6]: z.write(f, "Photos/" + f.name)
a = (root / P / "Coast.jpg").read_bytes()
put(L+"Coast copy.jpg", a, days=2); put("Desktop/Coast.jpg", a, days=1); put("Desktop/To do.md", "- [x] Release\n- [ ] Rest\n", days=0)
rep = os.urandom(3_000_000); put(L+"Manual.pdf", rep, days=9); put(D+"Manual.pdf", rep, days=50)
for n, s in [("Holiday 2025.mp4", 2_300_000_000), ("Birthday.mov", 880_000_000), ("Clip.webm", 45_000_000)]: put("Videos/"+n, b"x", s, 40)
for k in range(1, 13): put(f"Music/Night Drive/{k:02} Track {k}.flac", b"x", 25_000_000 + k * 900_000, 100)
print("ok")
