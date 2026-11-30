"""Reference star positions for ll-gen's star-map tests (PLAN §13: star
positions within 0.5° of a reference). Synthetic J2000 positions, turned
into altitude and azimuth by astropy (precession, nutation, aberration; no
refraction) at four local times. Run with astropy 8:

    python reference.py > reference.csv
"""
import warnings
from zoneinfo import ZoneInfo
from datetime import datetime
from astropy.utils import iers
iers.conf.auto_download = False
iers.conf.iers_degraded_accuracy = "warn"
import astropy.units as u
from astropy.coordinates import SkyCoord, EarthLocation, AltAz
from astropy.time import Time

warnings.simplefilter("ignore")
CASES = [
    # name, local date-time, IANA zone, latitude, longitude
    ("london-midsummer", "2024-06-21T22:30", "Europe/London", 51.5074, -0.1278),
    ("new-york-christmas", "2023-12-25T21:00", "America/New_York", 40.7128, -74.0060),
    # 1.5 h after US clocks went forward (PDT, UTC−7).
    ("los-angeles-dst", "2024-03-10T03:30", "America/Los_Angeles", 34.0522, -118.2437),
    # British Standard Time: UTC+1 all year, 1968–1971.
    ("london-1970", "1970-01-15T20:00", "Europe/London", 51.5074, -0.1278),
]
POINTS = [(ra, dec) for ra in range(0, 360, 45) for dec in (-30, 20, 60)]
print("case,utc,lat,lon,ra,dec,alt,az")
for name, local, zone, lat, lon in CASES:
    t = datetime.fromisoformat(local).replace(tzinfo=ZoneInfo(zone))
    when = Time(t)
    here = EarthLocation(lat=lat * u.deg, lon=lon * u.deg, height=0 * u.m)
    frame = AltAz(obstime=when, location=here)
    for ra, dec in POINTS:
        c = SkyCoord(ra=ra * u.deg, dec=dec * u.deg, frame="icrs").transform_to(frame)
        print(f"{name},{when.utc.isot},{lat},{lon},{ra},{dec},{c.alt.deg:.5f},{c.az.deg:.5f}")
