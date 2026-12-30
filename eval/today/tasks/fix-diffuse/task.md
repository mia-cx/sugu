Images dithered with `diffuse` show faint diagonal streaks when `serpentine` is on. Without `serpentine` they look right. In a serpentine image every second row is walked from right to left, and the way errors spread to neighbouring pixels must be mirrored for those rows.

Fix it in `dither`. Keep the public interface as it is.
