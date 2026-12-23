"""The Cyrillic of the Russian pages, cut out of the Inter that the program carries: py scripts/fonts.py (needs fonttools and brotli).

The Latin letters of these pages are the files inter-400..700 that the drawn window uses. src/i18n/fonts.ts says which file is used for what."""
from pathlib import Path
from fontTools import subset

here = Path(__file__).resolve().parent.parent
fonts, out = here.parent / 'crates/bolttorrent_desktop/assets/fonts', here / 'public/fonts'
CYRILLIC = [*range(0x0400, 0x0460), 0x0490, 0x0491, 0x2116, 0x201E, 0x20BD]
LATIN = [*range(0x20, 0x7F), 0xA0, 0xA9, 0xAB, 0xB0, 0xB7, 0xBB, 0xD7, 0x2013, 0x2014, 0x2019, 0x201C, 0x201D, 0x2026, 0x2192, 0x2212, 0x2318]


def cut(source: str, name: str, letters: list[int]) -> None:
    o = subset.Options(flavor='woff2', layout_features=['kern', 'tnum', 'calt', 'case', 'mark', 'ccmp'], hinting=False, desubroutinize=True, notdef_outline=True)
    font = subset.load_font(str(fonts / source), o)
    s = subset.Subsetter(o); s.populate(unicodes=letters); s.subset(font)
    subset.save_font(font, str(out / name), o)
    print(f'{name:28}{(out / name).stat().st_size / 1024:6.1f} KB  {len(font.getBestCmap())} characters')


for weight, source in {400: 'Regular', 500: 'Medium', 600: 'SemiBold', 700: 'Bold'}.items():
    cut(f'Inter-{source}.ttf', f'inter-cyr-{weight}.woff2', CYRILLIC)
cut('InterDisplay-Medium.ttf', 'inter-display-ru-500.woff2', LATIN + CYRILLIC)
for weight, source in {600: 'SemiBold', 700: 'Bold'}.items():
    cut(f'InterDisplay-{source}.ttf', f'inter-display-cyr-{weight}.woff2', CYRILLIC)
