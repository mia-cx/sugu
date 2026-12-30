---
"@sugu/web": minor
---

The editor now supports decimal numbers. Write `1.5` or `2e10` for a `Float`, turn whole numbers into one with `Float#fromInt(n)`, and show it with `print` or `String#fixed(x, digits: 2)`. A division by zero or an overflow stops the program where it happens.
