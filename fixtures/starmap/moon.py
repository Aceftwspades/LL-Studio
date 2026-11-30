"""Reference moon phases for ll-gen's star-map tests: astropy's illuminated
fraction and whether the moon is waxing, at noon UTC on dates across
2023–2025 and 1970. Run with astropy 8:

    python moon.py > moon.csv
"""
import warnings
from astropy.utils import iers
iers.conf.auto_download = False
iers.conf.iers_degraded_accuracy = "warn"
from astropy.coordinates import get_body, get_sun
from astropy.time import Time
import numpy as np

warnings.simplefilter("ignore")
print("utc,lit,waxing")
dates = ["1970-01-15T19:00:00"] + [f"{y}-{m:02d}-{d:02d}T12:00:00" for y in (2023, 2024, 2025) for m in (1, 4, 7, 10) for d in (3, 11, 19, 27)]
for t in dates:
    when = Time(t, scale="utc")
    sun, moon = get_sun(when), get_body("moon", when)
    elong = sun.separation(moon)
    # Phase angle from the elongation and the distances.
    i = np.arctan2(sun.distance * np.sin(elong), moon.distance - sun.distance * np.cos(elong))
    lit = (1 + np.cos(i)) / 2.0
    # Waxing: the moon east of the sun (ecliptic longitude ahead by < 180°).
    from astropy.coordinates import GeocentricTrueEcliptic
    ls = sun.transform_to(GeocentricTrueEcliptic(equinox=when)).lon.deg
    lm = moon.transform_to(GeocentricTrueEcliptic(equinox=when)).lon.deg
    waxing = ((lm - ls) % 360.0) < 180.0
    print(f"{when.isot},{float(lit):.4f},{int(waxing)}")
