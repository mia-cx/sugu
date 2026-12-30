# What the first image plugin costs

A megapixel took **26 ms to pass through Sugu unchanged and 1.16 seconds
with Bayer**. The interpreter spent about 98% of the time on the extra work
in the plugin. A faster way to pass rows would save at most a small part of
that time. For a live preview, try running the same code as machine code.

## Run it

```sh
cd examples/photo
cargo bench --bench rows
```

The [benchmark](../../examples/photo/benches/rows.rs) passes the same 1000 × 1000
RGBA image to two scripts. One returns each row untouched. The other applies
[8 × 8 Bayer](../../examples/photo/bayer.sg) at full strength. Each time includes
one compilation, converting bytes to integers and back, 1000 calls, checking
the results and building a new image. File handling and palette matching
are outside the measurement.

On Linux amd64 with a Ryzen 9 7950X, five runs of the release benchmark gave
medians of 25.9 ms and 1162 ms. The difference of 1136 ms estimates the extra
cost of Bayer, including its extra compilation work. Peak resident memory
for the whole process ranged from 10,940 to 11,204 KiB across those runs.
That includes the input and output images. The interpreter gets a row at a time.

## What matched

The [photo tests](../../examples/photo/src/main.rs) run the
[Bayer comparison](gpu-execution.md) on the CPU. Each of the 64 ranks sees
every red byte. Alpha varies down to zero. At strengths 0, 1, 125, 300, 500,
733, 999 and 1000, all 524,288 bytes matched Ditherette's `perturb` before
palette matching. The widest supported row, 16,384 pixels, also fit the
default budget.

The [command test](../../examples/photo/tests/plugin.rs) changes the plugin
file between calls to the same binary. A loop that runs out of fuel on the
second row, a short row, an invalid channel and a request for standard
input all leave the input and the previous output intact.

## Half the size

[Half the size](../../examples/photo/half.sg) takes two rows and returns a shorter one. The same
megapixel took 571 ms (567 to 575 in three runs), again nearly all of it in the interpreter.
On opaque noise with even sides, all bytes matched Ditherette's area resize.

A fixed budget didn't fit both plugins. The default of 1,000,000 units of fuel was enough for
Bayer on the widest row, but not for two such rows here. So the host gives 500 units per pixel
of width now. A loop without an end still stops.
