The cutter decodes escapes, reports malformed input first, and fits a
title on one or two lines. Preserve its choice of the last usable break,
its one-line preference and the error objects. The saved cut positions
count encoded bytes, while the printed title uses code points. A
multibyte character before a mark can move the cut or hide a usable one.

```text
fails = ["example-poet", "shifted", "combining", "repeated"]
```
