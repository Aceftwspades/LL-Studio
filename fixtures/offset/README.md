# Offset fixtures

**Source:** LL Studio's own geometry. **Owner:** `ll-core::ops` tests. **Regenerate:** not needed; it is a fixed input, not an expected output.

`hole-ring.txt`: one hole in the wood of a 230 mm ripple piece (6 sources, level 0.15, 2.5 mm walls), one `x,y` point in µm per line, clockwise. When the generator grew that wood by 1.25 mm (half a wall, joins flattened to 10 µm), i_overlay's offset left a 3 µm² sliver of the hole beside its corner at (29524, 11400), which turns by half a degree. The sliver was a speck of hole inside the grown wood, and a closing would have blown it up to a disc 1.25 mm round. `ll-core`'s offset tests grow a square of wood with this hole and check that no such sliver is left.
