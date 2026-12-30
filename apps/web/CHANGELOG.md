# @sugu/web

## 0.2.0

### Minor Changes

- 1ce512d: The editor now accepts `&xs[i]` and `&mut xs[i]`. Use `replace(&mut xs[i], next)` to keep the previous element without shifting the others. `Array#copy(&xs)` gives you an independent array when its elements can be copied.
- 9fd3161: The editor now supports `break` and `continue` in loops.
- ece605f: In the editor, build labels like `"line " + String#fromInt(3)`, compare strings, read bytes, slice UTF-8 text and join a list of strings.
- 4efcd63: Programs in the editor can look for text with `text#find(text, part: part)`, which gives the place or `None`.
- 0ad6edd: The editor now supports loops over arrays, as in `for x in &xs` and `for x in &mut xs`.
- 81bf2f9: The editor now supports counting loops, as in `for i in 0..10`.
- 766c306: The editor now supports `move struct`, `move` and `replace`. Use them to pass a value to a new owner or exchange it for another value.
- 59e0518: Sugu now moves the whole picture. The birds fly, clouds drift, the sun shimmers in the heat and the boat rocks. Each has its own function to edit in `lake.sg`.
- 25037e2: The editor now supports arrays. Start with `let xs = [1, 2]`, append with `Array#push(&mut xs, 3)` and read the first element with `xs[0]`.
- c6892f3: Programs in the editor can turn text into a number with `text#parseInt(text)`, which says why when it can't.
- 5f1c3bc: Programs in the editor can import `std::text` to search, split, trim and replace text.
- 00c5236: The trees on sugu.sh sway in the wind, and the birds fly away from your cursor. The sun shimmers more slowly.

### Patch Changes

- c9567e3: Changes to sugu.sh now go to staging.sugu.sh first.
- ad885e2: The page now says who Sugu is for: agents. "Point out what already exists" joins the goals.
- cdfe583: In the editor, a variable can now have the name of an imported module, as in `text#trim(text)`.
- 7fce791: The editor supports `Option<T>`. Return `Some(value)` or `None` and use `match` or `try` to handle the outcome.
- bee0dd8: The editor supports `Result<T, E>`. Use `try` to pass an error on or `match` to handle both outcomes.
- 59e0518: The picture on sugu.sh keeps its proportions at every window size.
- 0097613: Programs in the editor can import from the new standard library, starting with `std::math`.
