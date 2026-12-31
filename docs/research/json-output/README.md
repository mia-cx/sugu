# Writing JSON from existing values

GPT-6.3 Astra and Claude Opus 5.6 tried three outputs for
[#307](https://github.com/mia-cx/sugu/issues/307). Run these commands from the repository root.

```sh
program=docs/research/json-output
printf '1 files\n2 cli\n1 stack\n' | sugu run "$program" matrix
echo '{"rows":["ab","c"],"caret":{"row":2,"column":1},"selected":"b"}' | sugu run "$program" look
echo '[{"laundry":"P","customer":"A","count":2,"firstSerial":7,"lastSerial":20}]' | sugu run "$program" recall
```

The matrix reads the output of the [test scheduler](https://github.com/mia-cx/sugu/tree/proto/runner-queue/docs/research/runner-queue).
The other two commands read one JSON value per line in the shape a program holds in memory.
They isolate the editor snapshot in task 018 and the successful recall report in task 015.

Each command prints the same answer once per column below, from left to right.
The numbers count tokens at the call site and in the output function, including any new types.

| Output | Hand-written | From finished parts | Encode string lists | Encode a whole value |
| --- | ---: | ---: | ---: | ---: |
| CI matrix | 113 | 132 | 78 | 98 |
| Editor snapshot | 97 | 116 | 62 | 79 |
| Recall report | 88 | 95 | — | — |

The editor holds the caret as a struct but writes it as a pair. The scheduler groups tests in
a map but writes a list of jobs. Encoding a whole value in both cases costs a conversion.
Each recall row mixes strings and numbers, so neither kind of encoder fits.

The helpers in [emit.sg](emit.sg) accept finished JSON as strings. A missing quote can still
give invalid JSON. Only `strings` takes the raw values and quotes them itself.
`encodeMatrix` and `encodeView` stand in for code a compiler would generate.

Count the formatted functions in [main.sg](main.sg) with `o200k_base`, from `fn` through the final
newline. Use the same name for all versions of a function (`matrix`, `lookJson`, `recall`).
For the last column include the declarations of `Job` and `Matrix` or `View` and spell both
encoder calls `json#encode`. Exclude the helpers, stand-ins and shared input code.
