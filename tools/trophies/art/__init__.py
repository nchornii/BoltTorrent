"""The trophies, one function each. The names are the awards' keys in `achievements.rs`."""
import importlib
import pkgutil

from kit import Trophy

ORDER = """first_copy copies_10 copies_100 copies_1000 copies_10000 ratio_2 ratio_5 ratio_10 ratio_50 ratio_100
up_100g up_1t up_10t up_100t
first_download downloads_10 downloads_100 downloads_1000 down_100g down_1t down_10t
first_incoming air_day air_week air_month crowd_25 crowd_100
streak_7 streak_30 streak_100 streak_365 veteran veteran_2 veteran_3 rescuer rescuer_10 last_seed
feeds seeker author timetable order night_shift night_owl night_100
phoenix super_seed hush lightspeed sprint midnight all_day big_catch patience whale ant jackpot balance
faithful full_moon friday_13 leap_day new_year anniversary hidden""".split()
_DRAW = {}


def trophy(key, fit=None, acts=False):
    """`fit`: (k, point) draws all of it k times the size about the point, to keep it off the edges.
    `acts`: it is drawn in two acts, how it comes and how it lives after that (`Trophy.act`)."""
    def keep(f):
        assert key in ORDER and key not in _DRAW, key
        _DRAW[key] = f, fit, acts
        return f
    return keep


def build(key, act=None):
    """The trophy as it rests and loops; `act="in"`: how it comes, if it has that."""
    draw, fit, acts = _DRAW[key]
    assert acts or act is None, f"{key} is one scene"
    t = Trophy(key, (act or "calm") if acts else None)
    t.fit = fit
    draw(t)
    return t


def files(key):
    """What is written for it: the name of each file and the act in it."""
    return {key: None, key + "_in": "in"} if _DRAW[key][2] else {key: None}


for _m in pkgutil.iter_modules(__path__):
    importlib.import_module(f"{__name__}.{_m.name}")
ALL = [k for k in ORDER if k in _DRAW]
