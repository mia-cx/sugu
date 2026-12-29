The `pixels` module changed: `read` and `write` now take a point and handle a whole pixel at a time. `dither` still uses the old functions and no longer compiles.

Update `dither` to the new interface. It must behave exactly as before, and its public interface stays the same.
