# What an image plugin costs

As machine code, a Bayer plugin takes **42 ms for a megapixel**. In the interpreter, the same
file takes 1.1 seconds. Both give the same bytes.

| One megapixel | Interpreter | Machine code |
| --- | --- | --- |
| Each row unchanged | 26 ms | 5 ms |
| [Bayer](../../examples/photo/bayer.sg) | 1.1 s | 42 ms |
| [Half the size](../../examples/photo/half.sg) | 550 ms | 22 ms |

A photo of 3462 × 2309 pixels, made half its size and then dithered, took 0.35 s instead of
6.5 s. That is the whole command, with reading the JPEG, matching the colours and writing the PNG.

## Run it

```sh
cd examples/photo
cargo bench --bench rows
```

The [benchmark](../../examples/photo/benches/rows.rs) passes the same 1000 × 1000
RGBA image to each script, both ways. Each time includes one compilation, converting bytes to
integers and back, one call per row (or per two rows), checking the results and building a new
image. File handling and palette matching are outside the measurement. It takes the middle one
of five runs, and stops if the two ways differ or a supported system uses the interpreter for both.

The table is from Linux amd64 with a Ryzen 9 7950X and gives the middle one of three runs of the
benchmark. For Bayer as machine code they gave 41, 42 and 48 ms. Apple silicon isn't measured yet.

[Which functions get machine code](../embedding.md#machine-code) is in the embedding guide.

## What counting costs

Every statement and every round of a loop counts, so that a loop without an end stops. The count
first lived in memory. Then Bayer took 92 ms, and a loop like it took 91 ms with the count and
38 ms without. Now the count stays in a register of the processor for the whole call, and the
same loop takes 38 ms with it. Reading and writing the three colours of each pixel in the list
is now the largest part, about 17 ms.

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

The plugin takes two rows and returns a shorter one. On opaque noise with even sides, all
bytes matched Ditherette's area resize.

A fixed budget didn't fit both plugins. The default of 1,000,000 units of fuel was enough for
Bayer on the widest row, but not for two such rows here. So the host gives 500 units per pixel
of width now. A loop without an end still stops, also as machine code.
