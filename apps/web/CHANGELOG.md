# @sugu/web

## 0.4.11

### Patch Changes

- 1d189fe: To ignore what a case holds, write `_` instead of a name, as in `Err(_) => return false` or `if let Some(_) = found`.

## 0.4.10

### Patch Changes

- 014872f: In `for row in &rows`, you can now write `Array#len(row)` and `for n in row`. Map values and borrowed match payloads work the same way.

## 0.4.9

### Patch Changes

- 1460976: The editor shows how to write an imported type or enum case when you mix up `#` and `::`. In a match arm, it reminds you to leave out the module and type.

## 0.4.8

### Patch Changes

- 519548a: Use `Array#insert(&mut xs, i, value)` to put an item at any position from zero through the length of the array.

## 0.4.7

### Patch Changes

- e894513: The guide for agents says that a subfolder with its own `main.sg` is another program. An old copy of a program no longer breaks the check of the new one.

## 0.4.6

### Patch Changes

- d0ffb0b: When a JSON number doesn't fit an `Int`, the message says what holds it: a `Float` up to 2^53, or its text from `json#number`.
- d4dd7f3: `json#decode` reads a list into a struct, with the items in the order of its fields. For example, `["Ada", 30]` fits a struct with `name: String` followed by `age: Int`.
- cceb6b6: The guide shows how to read a borrowed array with `Array#len(xs)` and change it with `Array#push(&mut xs, 1)`.

## 0.4.5

### Patch Changes

- 1c09b89: When a function receives `xs: &Array<Int>` or `xs: &mut Array<Int>`, it can read the array with `Array#len(xs)` and `for x in xs`. Calls and loops that can change it still need `&mut`.
- af5a571: The guide for agents shows how to import another file, and how to read the whole input unchanged with `input#all()`.

## 0.4.4

### Patch Changes

- 560dec1: The editor explains how to get a value from a `match` and where to put an operator in a split condition. The guide shows how to check, test and run a program with several files.

## 0.4.3

### Patch Changes

- 053ef0c: Programs in the editor can use `text#codePoints("café")` to get one string per Unicode code point, `["c", "a", "f", "é"]`.

## 0.4.2

### Patch Changes

- 0f5d3d7: `Array#append(&mut xs, &more)` adds a copy of every element of another array. A line that starts with an operator such as `or` gets a message that says where it belongs.

## 0.4.1

### Patch Changes

- 7fda342: The guide at `/llms.txt` uses `main.sg` for its first example, the same filename a Sugu package starts from.

## 0.4.0

### Minor Changes

- 1d89ef4: Take another value when there is none with `??`, as in `path#parent(file) ?? "."`. Leave a function with any value when a call fails, as in `let first = try Array#min(&times) else return "no tests"`.

### Patch Changes

- 377c7cc: The shorter guide at `/llms.txt` links to a cookbook with complete examples for standard input, sorting and JSON files.
- b457b5c: The guide at `/llms.txt` explains how to set a script's memory limit and which permissions apply to programs it starts.
- c5fdd42: A test can use `try`, as in `expect(try half(4), 2)`. If the call fails, the test fails there and shows the error.

## 0.3.0

### Minor Changes

- 9263443: Agents can read a short guide to Sugu at `/llms.txt`.
- 3a8e33e: The editor now supports decimal numbers. Write `1.5` or `2e10` for a `Float`, turn whole numbers into one with `Float#fromInt(n)`, and show it with `print` or `String#fixed(x, digits: 2)`. A division by zero or an overflow stops the program where it happens.
- 7616a2d: The editor now supports enums. Declare cases such as `Word(String)` and `End`, then use `match` to handle them. The checker names missing cases. Use `match &value` to read an enum, result or option and keep the original value.
- 6e966df: The editor now supports `Map<K, V>`. Look up a value with `m[key]`, count with `m[key] = Map#getOr(&m, key, 0) + 1` and visit the keys in order with `for key in &m`.
- c0bca32: The editor now supports functions that can fail but have nothing to give back. They return `Result<Nothing, E>`, end with `return Ok()`, and `try save()` stands alone as a statement.

### Patch Changes

- 344b0c7: A call can borrow a value without a name, as in `String#join(&["a", "b"], "-")`.
- f0ff3c7: The guide shows how to look up calls on built-in types with `sugu interface Array`,
  `sugu interface Map`, `sugu interface String` and `sugu interface Float`.
- df771e9: The editor knows `String#fromCodePoint`, which makes a character from its number.
- 31ea745: `print` and strings show the case of an enum whose cases carry no values, as in `"cannot read \(name): \(e)"`.
- a29141e: The editor says so when a program needs files, which a page can't give it.
- 9150d0d: `if let Some(name) = value { ... }` runs a block only if there is a value.
- ef7755e: Read JSON into a declared type with `json#decode`. If a field is missing or has the wrong type, the error gives its path and byte offset.
- 344b0c7: Read JSON fields in one call with `json#stringField`, `json#intField` and `json#arrayField`.
- df771e9: Read JSON with `std::json` and write a JSON string with `json#quote`.
- 8960790: The editor knows `files#list`. Tests in it can list the folders in a map of files.
- ab439b7: The editor can sort lists, add them up and search them, as in `Array#sortBy(&mut people, by: .age)`.
- 24bee94: A loop over `rows[0]` can use separate fields of its element side by side, as one over `rows` could.
- 344b0c7: A loop can go straight over a result, as in `for word in &text#split(line, " ")`.
- 344b0c7: `main` can return `Result<Nothing, String>`. An error is printed, and the program ends with status 1.
- 48ac0e2: `main` can return `Result<Int, String>` to choose its status and still report an error, which ends the program with status 2.
- dc18d11: `for key, value in &map` gives both parts of each entry in insertion order, without a second lookup.
- 04cfa4f: `Map#sortBy(&mut counts, by: .value, descending: true)` puts the entries of a map in order.
- 7a7289a: `sugu interface` now shows `///` comments above struct fields and enum cases. Try `sugu interface std::files` to see what each file error means.
- dbf1627: Use `path#normalize` to simplify paths like `docs/../README.md` to `README.md` without reading the filesystem.
- 344b0c7: `path#join(".", name)` now returns `name`, so the same loop works at the root and in subfolders.
- d5c8d48: Use `std::path` to join paths or extract file names and `text#splitOnce` to split a line at its first separator.
- 77cde8a: The editor says so when a program needs input, which a page can't give it.
- 344b0c7: `Array#sort` and `Array#sortBy` can sort from most to least with `descending: true`.
- fbf1da4: The editor says so when a program starts other programs, which a page can't let it do.
- 98aab99: A string can hold values, as in `"\(count) files in \(folder)"`.
- 344b0c7: `try` can say what to return instead, as in `try json#parse(text) else e => Err(e.reason)`.
- 0e91d5d: In a loop, `try` can skip an item with `else continue` or end the loop with `else break`.
- ab439b7: The editor knows `x += 1`, `-=`, `*=`, `/=` and `%=`.
- 90067b0: The editor knows `files#walk`, which gives everything below a folder.
- fb46eb5: The editor says so when a program writes files, which a page can't let it do.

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
