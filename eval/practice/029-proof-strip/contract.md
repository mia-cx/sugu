The starter recognises the listed alphabet, accents, ignored separators
and question marks. It reports invalid readings and damaged strips and
returns overlapping spans at original positions. Preserve all of that.

It currently compares one piece with one piece, so a double letter on
one side cannot match two singles on the other. Extend the comparison
for æ, œ and ß in either case and direction. Keep wildcard and match
boundaries between whole pieces.

```text
fails = ["example-double","stock","reverse","across-pieces","multiple","overlapping-doubles","umlaut-is-no-ligature"]
```
