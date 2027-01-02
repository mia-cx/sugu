# Sugu alpha

This is the language and CLI contract for `0.1.0-alpha.1`. For a first program,
run `sugu guide` or read the [guide for agents](for-agents.md).

## Commands

```text
sugu check [--json] PATH        check a program and flag repeated functions
                                (--no-cache checks every module again)
sugu run PATH [ARGUMENT]...     check, then run the program
sugu PATH [ARGUMENT]...         the same, when PATH ends in .sg or has a slash
sugu --read FOLDER PATH ...     the same, and let it read the files in FOLDER
sugu --write FOLDER PATH ...    the same, and let it write files there
sugu --no-write PATH ...        the same for a program that writes, but refuse every write
sugu --run NAME PATH ...        allow this program (repeat --run for each name)
sugu --memory MIB PATH ...      set the script's heap limit in MiB (default 512)
sugu --interpret PATH ...       the same, without generating machine code
                                (also after `run`)
sugu test [--json] PATH         run the tests in a file or package
sugu test --faults [--json] PATH
                                plant faults and list those that no test notices
sugu fmt [--check] PATH         lay out a file, or every file of a package
sugu interface [--no-docs] PATH|MODULE|TYPE
                                print exports or the calls on a built-in type
sugu emit c PATH                check, then print the generated C to stdout
sugu emit js PATH               check, then print a JavaScript module to stdout
sugu emit js --lib [--host NAME=FILE]... DIR
                                let JavaScript call the exports of main.sg
                                (check and test take --lib and --host, too)
sugu build PATH -o OUTPUT       check, generate C, and compile it to a native executable
                                (--no-cache compiles every module again)
sugu guide                      print a short guide to the language, with examples
sugu help                       print usage (also -h, --help)
sugu --version                  print the version (also -V)
```

`PATH` can be a single source file with any extension, or a
[package directory](#packages). A `main.sg` that imports its neighbours stands for its
folder. Try `cargo run -- run examples/bayer`.

Pass `--no-alloc` to `check` or `build` for a target without an allocator.
Both inspect function bodies again, including private functions in imported
modules. `check` includes unused modules and still type-checks tests, which
may allocate even when the target has no allocator. `build` checks only
the modules it compiles and leaves tests out. Creating or growing an array or
map, or freeing its storage, requires an allocator. Borrowed reads work without
one. Creating text also requires an allocator, including interpolation,
`String#fromCodePoint`, reading input and even `json#decode` of an integer,
which may need an error message. The check covers Sugu operations only.

[`examples/bare`](../examples/bare) runs such a program on a machine without an operating
system. Its C is compiled with `SUGU_STACK_SIZE`, the bytes of stack below `main`. It then
includes nothing from an operating system for the stack, and the machine supplies
`sugu_stop`, which gets the message and place of every panic.

For a package, `check` reads each file and reuses a successful check when
the source text is unchanged, its imports still exist and the declarations
it used still match. An edit to a private function only rechecks its file.
Results live in `check-2` beside the object cache described below, up to 64 MiB.
You can delete them at any time. `--no-cache` skips both reading and writing
the cache and works with `--json`.

On Linux x86-64 and macOS on Apple silicon, `run` reuses machine code for unchanged
modules of a package. It checks that the declarations they use still match
and that the program needs the same functions and stack checks. The code
and function summaries live in `code-1` beside `check-2`, up to 256 MiB.
You can delete them at any time. Running a single file or passing
`--interpret` skips this cache.

`fmt` gives every program one layout, whatever its line breaks and spacing were. A
statement or signature stays on one line if it fits in 100 columns. Otherwise it breaks
after its loosest operators, or without any, inside the last brackets that open within the
100 columns, with one item per line. Blocks always break, and `{}` is an empty one. Comments stay with the code they
stand beside or above, and at most one blank line is kept between statements. A file with
a syntax error is reported and left as it is. `fmt --check` changes nothing, prints the
files that would change and exits with 1 if there are any.

`interface` prints exported structs and enums followed by exported function signatures,
with each module under a `// PATH` comment. `--no-docs` leaves out the
documentation. For a single file, `interface` looks for the nearest enclosing
directory with a `main.sg`. It follows imports needed by public declarations
from that root and prints only the requested file. Without a `main.sg`, pass
the directory to resolve local imports. It reports syntax errors and mistakes
in exported declarations, and leaves the rest to `check`.

`sugu interface Array` lists calls such as `Array#len(&xs)`. The other built-in
types with calls are `Map`, `String` and `Float`. They need no import. An existing
file or directory with the same name takes precedence.

In these listings, `T` stands for an element type, `K` for a key and `V` for a value.
`by: .field` takes a field path such as `by: .person.age`. For a map, choose
`by: .key` or `by: .value`. The notation `descending: Bool = false` means you may
omit this named argument when sorting. These are forms the built-ins accept.
Functions you declare yourself take neither type parameters nor default arguments.

Each module becomes one C file. `build` compiles them in parallel and links
them. The C goes to the compiler on standard input, and object files live in a
private temporary folder that is removed afterwards. The compiler is the program
named by the `CC` environment variable, or `cc` when `CC` is unset or empty. `CC`
names one program, run directly without a shell; it is not split into arguments.
The options include `-std=c11 -O2 -ffp-contract=off`. GCC and Clang are the supported compilers,
because the generated code uses `__builtin_*_overflow`. `build` refuses an
`OUTPUT` that is a source file of the program or any other existing `.sg` file,
including through a symlink.

`build` keeps object files in `$XDG_CACHE_HOME/sugu/objects-2`, or `~/.cache/sugu/objects-2`
(`~/Library/Caches/sugu/objects-2` on macOS), and reuses those of modules that haven't
changed. A new compiler, option or system header compiles everything again. The folder
holds up to 256 MiB, drops what was unused for longest, and can be deleted at any time.
On a package build, Sugu follows imports from `main.sg`. When a module's check
is current and its object is intact, Sugu links the object without checking the
module or generating its C again. A missing object triggers an ordinary build
that generates all the C and still reuses any intact objects.
`build --no-cache` bypasses both caches.

Sugu links what lies in its cache, so it uses one only if nobody else can change it: the
folder, its entries and every folder above must belong to you or the system, and not be
writable by others or a group. Folders like `/tmp`, where only the owner of something can
replace it, are fine, and so is everything below a folder that is closed to others. Without
a safe cache, Sugu works as with `--no-cache` and doesn't say so. The usual reason is a
`~/.cache` that a group can write to, in a home that others can enter. `chmod g-w ~/.cache`
helps. On macOS, Sugu doesn't look at access lists, so give no other user access to your
caches with one.

The unfinished parts of a build lie in the cache as well, also with `--no-cache`, or in the
temporary folder if the cache can't be used. A build that was stopped can leave some, and a
build on a later day removes them.

With `CPATH`, `C_INCLUDE_PATH`, `COMPILER_PATH`, `GCC_EXEC_PREFIX`, `CCC_OVERRIDE_OPTIONS` or
`SDKROOT` set, no object is reused or kept, because what they lead to can change at any
moment. Sugu can't protect a build from what these variables and `LIBRARY_PATH` name, so
point none of them at a folder that a script may write to.

A `CC` that is a script gets no cache. If yours is another kind of wrapper that changes
its own options, pass `--no-cache`.

`emit c` prints a package's C files one after another, each starting with a
`/* Module NAME */` comment. They are separate files, so the output of a package
is for reading and doesn't compile as one file.

`emit js` prints one JavaScript module with everything that `main` reaches:

```sh
sugu emit js app.sg > app.mjs
node app.mjs
```

It runs in Node and in browsers. `print` writes to the console, and a panic gives the same
message and place as elsewhere, with status 101 in Node. What `main` returns becomes the
status there, too. `emit js` can do the whole language, with the arguments that Node gets.
A program that reads input or files, writes files or runs other programs is refused with
the function that does so.

With [`--lib`](embedding.md#javascript), the directory still needs `main.sg` but the file
needs no `main` function. Importing the module runs no Sugu code. Call `create()` to
get its exported functions. A page can supply functions of its own with `--host`.
`check` and `test` take the same options for such a package. A test has no page, so it
fails at a call into one. Keep what decides apart from what shows, as `update` and `view`
in the [counter](../examples/counter/app/main.sg), and test the first.

### Exit status

| Status | Meaning |
| --- | --- |
| 0 | success |
| 1 | the program has an error, a file cannot be read, or the C compiler failed |
| 2 | invalid command line |
| 70 | internal compiler error: the IR validator rejected the compiler's own output |
| 101 | the program panicked (`run`, and native executables) |
| 141 | nobody reads the output any more (`run`, and native executables) |

A program that runs can choose any status from 0 to 255 for itself, as described under
[arguments and input](#arguments-and-input).

### How much memory a script gets

By default, `sugu run` allows 512 MiB for live arrays, maps and computed text,
including input and file contents. Each nonempty computed string costs its
UTF-8 length plus 96 bytes. Exceeding the budget panics with `out of memory`.

Set a different limit in whole MiB, from 1 up, with `sugu --memory 2048 report.sg`.
The same limit applies with `--interpret`. Tests get 64 MiB each. An app that
embeds scripts [sets its own limit](embedding.md#execution-limits).
Executables from `sugu build` have no Sugu heap budget. The [file size
limit](#reading-a-file) applies in all cases.

### Diagnostics

On a successful check, `sugu check` warns on stderr when a whole function
repeats an earlier one. It gives both locations, in file path and then
line order. The exit status stays 0. Only the text form of `check` gives
these warnings.

Both functions must have at least 20 tokens from `fn` through the closing
brace. The checker compares types, operations, constants and the functions
called. It ignores layout and local names. Two exported functions must also
have the same parameter names. Tests and compiler-generated functions are
left out.

Compile errors go to stderr, one per line:

```text
PATH:LINE:COLUMN: error: MESSAGE
```

`check --json` prints a JSON array to stdout instead, and `[]` on success. The exit
status stays the same. Each error has these fields:

| Field | Value |
| --- | --- |
| `code` | what kind of mistake it is, from the [list of codes](errors.md) |
| `file` | the path of the file |
| `line`, `column` | the position, or `null` when the error is about a whole file |
| `message` | the same text as without `--json` |
| `fix` | `null`, or an edit that is certain to be right: `start` and `end` are byte offsets in the file, counted from 0 with `end` excluded, and `replacement` is the new text for that range |

Apply one fix per file, then check again. An internal compiler error prints to stderr
only.

Lines and columns start at 1. Columns count Unicode scalar values, so a tab is
one column. An encoding error points to the first invalid byte, with its column
counted after the valid characters before it. The lexer and parser stop at the
first error in the file, and the other files of a package are still checked. When
a module has syntax or signature errors, calls into it from other modules are
checked once those are fixed. The checker reports unknown imports, function
signatures and the entry point first. If all signatures in the file are valid, it
also reports at most one body error per function, in source order.

## Language

### Source text

- A source file is UTF-8 text.
- A first line that starts with `#!` is skipped, so an executable file with
  `#!/usr/bin/env sugu` on top runs by itself.
- `//` starts a comment that runs to the end of the line. There are no block
  comments. Lines starting with `///` document the struct, enum, function, field or
  enum case below them. A `///` line just before the closing brace of a struct or
  enum has nothing to document and is an error. Inside a function or beside a field
  or case, `///` is an ordinary comment. So are four or more slashes anywhere.
- Spaces, tabs, and carriage returns separate tokens. Newlines end statements
  (see [Statement ends](#statement-ends)).
- Identifiers match `[A-Za-z_][A-Za-z0-9_]*`. Identifiers are ASCII only;
  non-ASCII text may appear only in strings and comments.
- Keywords: `import export struct enum move fn let if else while for in return break continue true false and or not try match None`.
- Reserved words, rejected wherever they appear with "this alpha does not
  support": `async await region trait`. The word `mut` is reserved for use after `&`.

### Statement ends

A newline ends a statement when it follows a token that can end one: an
identifier, a number or string literal, `true`, `false`, `None`, `return`, `break`,
`continue`, `)`, `]` or `}`.
Newlines inside parentheses or square brackets never end a statement, so argument and parameter
lists may span lines. Other newlines are ignored, so a line ending in `+`, `,`,
`(`, `{`, or `=` continues on the next line.

Consequences:

- After an `if`, `else` must be on the same line as the `}` before it.
  A `match` arm starting with `else` goes on its own line.
- A line that starts with a binary operator does not continue the line above.
- Semicolons are not used and are rejected.

### Literals

- **Integers** are decimal digits with no sign, separators, or leading zeros
  (`0` itself is fine). A literal must fit in `Int`. A unary `-` applied to a
  literal belongs to the literal, so `-2147483648` is valid while `2147483648`
  alone, or after a binary `-` as in `1 - 2147483648`, is not.
- **Booleans** are `true` and `false`.
- **Strings** are written in double quotes and cannot span lines. Escapes:
  `\n` newline, `\t` tab, `\r` carriage return, `\\` backslash, `\"` quote. `\(` starts
  a [value inside the string](#values-inside-a-string). Any
  other backslash sequence is an error. A raw NUL character is an error. Every
  other character, including tabs and non-ASCII UTF-8, stands for itself.

### Values inside a string

`\(` and the matching `)` in a string hold an expression. Its value stands there as text.

```sugu
fn change(path: String, old: Int, new: Int) -> String {
    return "~ \(path): \(old) -> \(new), \(new - old) more"
}

test "says what changed" {
    expect(change("a.txt", old: 2, new: 5), "~ a.txt: 2 -> 5, 3 more")
}
```

- The value is a `String`, `Int`, `Float`, `Bool` or [an enum that shows its name](#showing-a-case),
  and looks as `print` shows it. Nothing is added around it. For anything else, choose a field or
  write a function that gives a string.
- Values are evaluated once, from left to right. Each becomes text before the next one is
  evaluated, so a later one that changes a variable doesn't change what an earlier one shows.
- A `try` in there works as in the argument of a call, also with `else`.
- The expression follows the usual rules, but stays on the line of its string. It can hold calls,
  parentheses and other strings, which can have values inside, too. It can't hold a comment, and
  it can't be empty.
- To write a backslash before a parenthesis, double it: `"\\("`. Braces and `$` mean nothing special.
- Such a string is made while the program runs, like one that `String#join` gives. So it needs
  memory, and can't be the name of a test.
- `sugu fmt` leaves the string as it is written.

### Types

| Type | Values |
| --- | --- |
| `Int` | signed 32-bit integers, -2147483648 to 2147483647 |
| [`Float`](#decimal-numbers) | finite IEEE 754 binary64 numbers, such as `1.5` |
| `Bool` | `true`, `false` |
| [`String`](#strings) | immutable UTF-8 text |
| [`Array<T>`](#arrays) | an ordered, growable list of values of one type |
| [`Map<K, V>`](#maps) | values looked up by integer or text keys, in [insertion or sorted order](#sorting-a-map) |
| [`Result<T, E>`](#recoverable-failures) | either a success `Ok(T)` or a failure `Err(E)` |
| [`Option<T>`](#optional-values) | either a value `Some(T)` or `None` |
| [Named enum](#enums) | one of the declared cases, with or without a value |
| [Named struct](#structs) | one or more fields of any of these types, including structs |

There are no implicit conversions. A function without `-> Type` returns no value;
calls to it may only be used as statements. Other type names, including `I64`,
`U8` and `Unit`, are rejected.

### Recoverable failures

Return a `Result<T, E>` when the caller can handle a failure. Use `try` to
pass it on and `match` to handle it.

```sugu
fn first(text: String) -> Result<Int, String> {
    if text == "" {
        return Err("empty input")
    }
    return Ok(String#byteAt(text, 0))
}

fn startsWithSlash(text: String) -> Result<Bool, String> {
    let byte = try first(text)
    return Ok(byte == 47)
}

fn main() {
    match startsWithSlash("/home") {
        Ok(found) => print(found)
        Err(reason) => {
            print(reason)
        }
    }
}
```

- `Ok(value)` and `Err(error)` take one positional value. Give them a result
  type through a return, typed binding, assignment, field, array element or
  argument. For example, write `let r: Result<Int, String> = Ok(3)`.
  The compiler cannot infer the other type from `let r = Ok(3)`.
- `try e` evaluates `e` once. For `Ok(value)` it gives the value. By default,
  `Err(error)` immediately returns `Err(error)` from the enclosing function.
  Both result types must have exactly the same error type, unless an
  [`else`](#another-error-for-try) says what to do on failure. Their success types
  may differ. Write `(try read()).field` to select a field of the success value.
- A failed `try` skips the rest of the expression. Earlier writes stand.
  It leaves the function unless [`else` says to `break` or `continue`](#try-in-a-loop).
  A return releases earlier arguments and other live owners as usual.
  A skipped operand of `and` or `or` never runs its `try`. A panic stays a panic.
- `match` is a statement. It evaluates its result once and runs just the
  matching arm. Write `Ok(name)` and `Err(name)` once each, in either order,
  on separate lines. Each arm binds its payload to a fresh local and runs
  one statement or a block. To ignore a payload, write `_` for its name, as in
  `Err(_)`. There are no nested patterns.
- A result is move-only if either payload type is move-only. For a stored
  owner write `try move r` or `match move r`. The chosen payload becomes
  yours. To inspect it in place, use [`match &r`](#copying-moving-and-borrowing).
  The usual rules for borrowing, moving and copying apply inside
  constructors and arms. Both arms that continue must leave a variable
  initialized for it to be used after the match.
- An expression statement cannot discard a `Result`. Handle it, return it,
  store it or pass it on. Write `try require(&mut p, "(")` when only failure
  matters. The success value can be discarded unless it too is a result.
- Arrays, maps, results, options, structs and enums may nest up to 32 levels in total.
  A result or option holds a tag and space for its largest payload, with
  the same 4,096-byte limit as a struct.

### Another error for `try`

A function often calls others that fail in different ways. `else` after a `try` says what
this function returns instead.

```sugu
import std::json
import std::text

fn port(config: String) -> Result<Int, String> {
    let doc = try json#parse(config) else e => Err("not JSON at byte \(e.at)")
    let word = try json#stringField(&doc, doc.root, "port") else Err("no port")
    return Ok(try text#parseInt(word) else Err("the port is no number"))
}

test "says what is wrong" {
    expect(port("{\"port\":\"80\"}"), Ok(80))
    expect(port("{\"port\":\"x\"}"), Err("the port is no number"))
    expect(port("{}"), Err("no port"))
    expect(port("{"), Err("not JSON at byte 1"))
}
```

- To return on failure, write `Err(...)` or `None` after `else`, whichever the function
  returns, or [`return`](#leaving-with-another-value) with any value. It is evaluated only if
  the `try` fails, and the function returns it at once.
- `else e => Err(...)` names the error of the failed `Result` first. `e` is a variable of its
  own, by the same rules as in an arm of `match`. Without a name, the error is released.
  A failed `Option` has nothing to name.
- It isn't a value to go on with, so `else 0` is an error. For an option,
  [`??`](#another-value-for-none) gives one. For a result, use `match`.
- `else` stands on the line where the `try` ends, except inside parentheses, where line
  breaks don't count. Inside a larger expression, put both in parentheses, as in
  `1 + (try f() else None)`. An argument doesn't need them.
- The value after `else` can fail as well, as in `Err(try reason())`. The function then
  returns that failure.
- What moves into the returned error is only gone if the `try` failed, and then the
  function has ended.

### Leaving with another value

`else return` leaves a function that returns something else than a failure.

```sugu
fn summary(times: &Array<Int>) -> String {
    let fastest = try Array#min(&times) else return "no tests"
    return "fastest \(fastest) ms"
}

fn size(text: String) -> String {
    let n = try half(String#len(text)) else e => return "bad: \(e)"
    return "half is \(n)"
}

fn half(n: Int) -> Result<Int, String> {
    if n % 2 == 1 {
        return Err("odd")
    }
    return Ok(n / 2)
}

test "says what is there" {
    expect(summary(&[30, 20]), "fastest 20 ms")
    expect(summary(&[]), "no tests")
    expect(size("abcd"), "half is 2")
    expect(size("abc"), "bad: odd")
}
```

- It works on an `Option` or a `Result`, in any function. The value follows the rules of a
  `return` statement. A function without a result takes `else return` alone.
- `else e => return ...` names the error, as before `Err(...)`.
- It can stand in the condition of a `while`, unlike `break` and `continue`.
- In a test, `else return` ends the test, which must have reached an `expect` by then.

### `try` in a loop

Use `else continue` to skip one item and `else break` to leave the loop.

```sugu
import std::input
import std::text

fn main() {
    while true {
        let line = try input#line() else break
        let n = try text#parseInt(line) else continue
        print(n)
    }
}
```

- Both work on an `Option` or a `Result`, whatever the function returns. Success gives
  the usual value. On failure, the error is released. To name it, use `match`.
- The jump skips the rest of the expression and releases its temporaries, including
  earlier arguments. The usual rules for `break` and `continue` apply to moves and to
  everything owned by the blocks they leave.
- The jump belongs to the innermost loop whose body contains it. A `for` evaluates its
  range or collection before it starts, so a jump there belongs to the surrounding loop.
  A jump outside a loop body or in a `while` condition is an error, even in a nested `while`.

### Success without a value

Some functions can fail but have nothing to give back. They return `Result<Nothing, E>`.

```sugu
fn check(age: Int) -> Result<Nothing, String> {
    if age < 0 {
        return Err("an age can't be negative")
    }
    return Ok()
}

fn both(a: Int, b: Int) -> Result<Nothing, String> {
    try check(a)
    try check(b)
    return Ok()
}

fn main() {
    match both(3, -1) {
        Ok => print("fine")
        Err(reason) => print(reason)
    }
}
```

- `Nothing` stands only in the first place of a `Result`. There is no value of it, and no
  variable, field, parameter or list can have it as its type.
- `Ok()` is the success. The end of the function doesn't stand for it, so a forgotten
  `return Ok()` is an error like any missing return.
- The arm is `Ok =>`, without a name. `Ok(value) =>` is an error here, and `Ok =>` is one
  where there is a value.
- `try f()` stands alone as a statement. It gives nothing that could be used.
- Everything else is as for other results: it can't be ignored, and it can be stored,
  passed on and compared, as in `expect(check(3), Ok())`.
- A host writes `Result<(), E>` in Rust.

### Optional values

Return `Option<T>` when finding nothing is an ordinary outcome.

```sugu
fn firstByte(text: String) -> Option<Int> {
    if text == "" {
        return None
    }
    return Some(String#byteAt(text, 0))
}

fn beginsWithSlash(text: String) -> Option<Bool> {
    return Some(try firstByte(text) == 47)
}

fn main() {
    match beginsWithSlash("/home") {
        Some(found) => print(found)
        None => print("empty input")
    }
}
```

- `Some(value)` takes one positional value. Write `None` without parentheses.
  Both need an option type from context, as for `Ok` and `Err`. Write
  `let at: Option<Int> = None` or `let at: Option<Int> = Some(0)`.
  `None` is a keyword and cannot be a name.
- `match` evaluates its option once. Write `Some(name)` and `None` once each,
  in either order. Only `Some` binds a value. The same arm and scope rules
  apply as for results.
- In a function returning `Option<U>`, `try` on an `Option<T>` gives the
  value of `Some` or immediately returns `None`. The two payload types may
  differ. Evaluation order, short-circuiting and cleanup follow the result
  rules. To switch between an option and a result, say what to return
  [after `else`](#another-error-for-try). In a loop, [`else` can also skip an item
  or leave the loop](#try-in-a-loop).
- An option is move-only exactly when its payload type is, even when empty.
  Use `match move x` or `try move x` for a stored move-only option.
  Use [`match &x`](#copying-moving-and-borrowing) to keep it. An expression
  statement may discard an option.

`if let` runs a block only if there is a value.

```sugu
fn label(name: Option<String>) -> String {
    let text = "nobody"
    if let Some(found) = name {
        text = "for \(found)"
    }
    return text
}

test "names who it is for" {
    expect(label(Some("Mia")), "for Mia")
    expect(label(None), "nobody")
}
```

- `if let Some(found) = name { ... } else { ... }` is a `match` on `name` with a
  `Some(found)` arm and a `None` arm. Without `else`, the `None` arm is empty. `found` is
  visible only in the first block. `if let Some(_) = name` only asks if there is a value.
- Everything else follows `match`: it evaluates the option once, `move name` consumes it, and
  `&name` lends it, as in `if let Some(found) = &row.label`.
- `else if let` and `else if` can follow, as after any `if`.
- It takes options only. The missing half of a result is a failure, which `match` or
  [`try` with `else`](#another-error-for-try) handles.

#### Another value for `None`

`a ?? b` is the value in the option `a`, or `b` if there is none.

```sugu
struct Check {
    name: Option<String>
    context: Option<String>
}

fn title(check: Check) -> Result<String, String> {
    return Ok(check.name ?? try check.context else Err("no name"))
}

test "takes the first that is there" {
    let none: Option<Int> = None
    expect(none ?? 3, 3)
    expect(none ?? Some(4) ?? 5, 4)
    expect(title(Check(name: Some("a"), context: Some("b"))), Ok("a"))
    expect(title(Check(name: None, context: Some("b"))), Ok("b"))
    expect(title(Check(name: None, context: None)), Err("no name"))
}
```

- For an `Option<T>` on the left, the right side must be a `T`, and so is the whole. It takes
  its type from there, so `move found ?? []` works for an `Option<Array<Int>>`.
- The left side is evaluated once. The right side is evaluated only for `None`. A move there
  counts as one that may have happened, as on the right of `or`.
- It binds loosest of all operators and goes to the right: `a ?? b ?? c` is `a ?? (b ?? c)`,
  and `a ?? 1 + 1` is `a ?? (1 + 1)`. The right side can be a whole `try ... else ...`.
- `Some("")` is a value.
- A `Result` on the left is an error, because its error would be lost without a trace. Use
  `match`, or leave with [`else return`](#leaving-with-another-value).

### Enums

An enum lists the cases a value can have. Here a word carries its spelling
and the end of input has no spelling. An empty word is still a word.

```sugu
enum Token {
    Word(String)
    End
}

fn main() {
    let token = Token#Word("red")
    match token {
        Word(text) => {
            token = Token#End
            print(text)
        }
        End => print("done")
    }
}
```

- Declare at least one case, one per line. Each case has a unique name
  within its enum and carries either one value or none. Use a struct for
  several fields. Any value type can be a payload.
- Always name the type when constructing a value. Write `Token#End` without
  parentheses or `Token#Word("red")` with one positional argument. The
  constructor determines the type even without an annotation.
- `export enum` publishes every case. Its payload types must be public.
  The same naming and import rules apply as for [structs](#structs).
  After `import scanner as scan`, write `scan::Token` for the type and
  `scan::Token#End` for a value. Two enums can both have an `End` case.
  Even identical declarations in different modules define distinct types.
- An enum can be a field, array element, map value, result or option payload,
  parameter or return type. It counts as one of the 32 nesting levels.
  The tag, largest payload and padding must fit in 4,096 bytes. An enum
  cannot contain itself, even indirectly through an array or another type.
  To represent a tree, store the nodes in an array and refer to children by index.
- Use `==` and `!=` on two values of the same copyable enum only when
  **every** case has no payload. Equal values have the same case.
  Enums cannot be map keys. Only results and options support `try`.
  In a test, `expect` compares the case first, then any payload.

#### Showing a case

If an enum is copyable and **no** case of it carries a value, `print`, `printError` and
[values inside a string](#values-inside-a-string) show the name of the case as it is declared.

```sugu
import std::files

fn load(name: String) -> Result<String, String> {
    return Ok(try files#read(name) else e => Err("cannot read \(name): \(e)"))
}
```

For a file that isn't there, this gives `cannot read notes.md: Missing`.

- The module and the type aren't shown, also for an enum of another module.
- An enum with a value in any of its cases is refused, whichever case a variable holds, and so is
  a `move enum`. Use `match` and show what you need. The same goes for a result or an option.
- To show a name needs no memory. A string with values inside needs it as always.
- Renaming a case changes what is shown. For text that others rely on, such as a file format,
  choose each word with `match`.

#### Matching cases

`match` is a statement. It evaluates its input once and runs one arm. The
input type determines the case names, so arms always use `Word(text)` and
`End`, even for an imported type. A payload needs a fresh local name, or `_`
to ignore it. The checker rejects a plain `Word` here. The name is visible only
in that arm. `_` names nothing, and the payload is still moved, copied or borrowed
as with a name. The body is one statement or a block.

List each case once in any order. If a case is added later, the checker names
the missing cases in each incomplete match. To handle all remaining cases
the same way, write a final `else` arm, not `_`. It needs at least one named arm
before it and at least one case left to handle. It binds nothing and covers
future cases too. A result or option still needs both named arms.

```sugu
enum Level {
    Info
    Warning
    Error
}

fn urgent(level: Level) -> Bool {
    match level {
        Error => return true
        else => return false
    }
}
```

#### Copying, moving and borrowing

An ordinary enum is copyable. In the first example, `match token` copies
the value. The arm can change `token` and still print `red`.

Declare a single owner with `move enum`, or `export move enum` to publish it.
This is required if any payload is move-only. Even a case without a payload
then has one owner. As with a [move-only struct](#move-only-structs), a
stored owner needs `move` and a fresh value from a call or constructor does
not.

```sugu
move enum Batch {
    Items(Array<Int>)
    Done
}

fn main() {
    let batch = Batch#Items([2, 4])
    match &batch {
        Items(xs) => print(Array#len(&xs))
        Done => print("empty")
    }
    match move batch {
        Items(xs) => {
            Array#push(&mut xs, 6)
            print(Array#len(&xs))
        }
        Done => print("empty")
    }
}
```

- `match move batch` consumes the whole value. The selected arm owns its
  payload. An `else` arm discards it. After the match, using `batch` requires
  a new value on every path that reaches that use.
- `match &batch` borrows an enum, result or option for reading. The payload
  name refers to the value in place, like a read-only parameter. A copyable
  payload can be copied. An owner cannot be moved out. The borrow ends when
  the arm exits, including on an early return, `break` or `continue`.
- Borrow a variable, field or indexed element. In `match &xs[i]` or
  `match &m[key]`, evaluate the indices or keys once from left to right
  and check the whole path before choosing an arm. An out-of-bounds index
  or missing key panics before any arm runs.
- Throughout the arm, even in `else`, nothing may change, replace, move or
  mutably borrow the matched place or anything overlapping it. Other fields
  of the same struct are free. Elements of one array or map overlap even
  at different indices or keys. `match &mut` is reserved for later.

### Decimal numbers

```sugu
fn average(xs: &Array<Float>) -> Option<Float> {
    if Array#len(&xs) == 0 {
        return None
    }
    return Some(Array#sum(&xs) / Float#fromInt(Array#len(&xs)))
}

test "the average of nothing is missing" {
    let prices = [1.5, 2.0, 4.0]
    expect(average(&prices), Some(2.5))
    expect(String#fixed(7.0 / 3.0, digits: 2), "2.33")
    prices = []
    expect(average(&prices), None)
}
```

A `Float` is a 64-bit number as in most other languages (IEEE 754 binary64). It holds about
16 decimal digits, so most results are rounded: `0.1 + 0.2` is `0.30000000000000004`. For
money, count cents in an `Int`.

- **Literals** have a point with digits on both sides, an exponent or both: `1.5`, `0.25`,
  `6.02e23`, `1e-9`. The part before the point has no leading zeros. The exponent is a small
  `e`, then perhaps a `-`, then digits without leading zeros. So `1e0` is fine, and `1E5`,
  `1e+5` and `1e05` are errors. A literal is rounded to the closest `Float`. It is an error if
  that is beyond the largest one, or zero although the literal isn't.
- **`Int` and `Float` never mix.** `x * 2` is an error that suggests `2.0`, and `x * n` one
  that suggests `Float#fromInt(n)`.
- **Operators** are `+ - * / %`, unary `-`, `== !=` and `< <= > >=`. Each result is the
  closest `Float` to the exact one, and the even one of two that are equally close. `a % b`
  is what remains after cutting `a / b` to a whole number, as for `Int`. It is always exact
  and has the sign of `a`.
- **Every `Float` is a finite number.** There is no infinity and no "not a number". A result
  that is still beyond the largest one, about `1.8e308`, after rounding panics with
  `float overflow`. Adding `1.0` to the largest one gives the largest one. Dividing by zero, also
  with `%`, panics with `division by zero`. So the first step that goes wrong is the one that
  shows, and `x == x` always holds.
- **There is one zero.** Nothing in a program, and no host, can see the `-0.0` of other
  languages. It always shows as `0.0`. A result too small to differ from zero is zero, without
  a panic.
- A program gives the same results on every system, interpreted and native. A compiler may not
  join two operations into one that rounds differently.
- A `Float` can't be a map key.

| Function | Result |
| --- | --- |
| `Float#fromInt(value: Int)` | the same number as a `Float`, always exact |
| `Float#round(value: Float)` | the nearest `Int`. A half goes away from zero, so `2.5` gives 3 and `-2.5` gives -3 |
| `Float#floor(value: Float)`, `Float#ceil(value: Float)` | the nearest `Int` that isn't larger, or isn't smaller |
| `Float#sqrt(value: Float)` | the square root as a `Float`, rounded like an operator. A negative number panics with `square root of a negative number` |
| `String#fromFloat(value: Float)` | the text that `print` shows |
| `String#fixed(value: Float, digits: Int)` | the number with exactly this many digits after the point, from 0 to 100. Anything else panics with `digits out of range` |

`round`, `floor` and `ceil` panic with `integer overflow` if the result doesn't fit in an `Int`.

**Text.** `print` and `String#fromFloat` round the exact value of the number to as few digits
as possible, so that they still read back as the same number. A half goes to the even digit.

- From `0.0001` up to but not including `1e16`, without looking at the sign, they are written
  out, always with a point: `3.0`, `-2.0`, `1234567.25`. Zero is `0.0`.
- Outside of that they have an exponent: `1e16`, `1.5e-7`. So the text is always a literal, or
  one with a minus sign.
- `String#fixed` rounds the exact value of the number, a half to the even digit. `2.675` gives
  `2.67`, because the closest `Float` lies a little below it. A result that rounds to zero has
  no minus sign.

`text#parseFloat(text: String) -> Result<Float, String>` reads such a text, whole numbers such
as `3`, and all that JSON allows, such as `1E+5`. Like `parseInt`, it fails with a message for
anything else, also for spaces around it, and for a number that is beyond the largest one
after rounding. One too small gives `0.0`.

A host in Rust uses `f64` and never gets a `-0.0` from a script. If it gives a script an infinity
or "not a number", the call fails with an error. In generated C a `Float` is a `double`, where
a zero can have a sign. Compile that C with `-ffp-contract=off` and link it with `-lm`, as
`sugu build` does.

### Strings

```sugu
fn main() {
    let name = "café"
    let label = String#slice(name, 3, 5) + String#fromInt(2)
    print(String#join(&[name, label], " / ")) // café / é2
}
```

A `String` is copyable. Assigning, passing or returning it shares its bytes.
Replacing one copy leaves the others unchanged. A literal lives for the
whole program. Computed text is freed with its last copy, including copies
in structs, arrays and maps. Each string holds at most 2,147,483,647 bytes.

These functions need no import. An import named `String` needs another
name, as in `import String as labels`. Arguments can be named as shown.

| Call | Result |
| --- | --- |
| `String#len(text: String)` | Number of UTF-8 bytes as an `Int`. |
| `String#byteAt(text: String, index: Int)` | Byte at the zero-based index as an `Int` from 0 to 255. |
| `String#slice(text: String, start: Int, end: Int)` | New `String` containing the bytes from `start` up to but excluding `end`. |
| `String#join(parts: &Array<String>, separator: String)` | One `String` with the separator between successive parts. No parts gives `""`. |
| `String#fromInt(value: Int)` | Decimal `String`, with a minus sign only for negative values and no leading zeros. |
| `String#fromCodePoint(value: Int)` | `Some` with the character that has this number in Unicode, such as `"é"` for 233, or `None` if there is none. That is a negative number, one above 1,114,111, and 55,296 to 57,343, which only UTF-16 uses. 0 gives a NUL character. |

`String#len("é")` is 2. Its bytes are 195 and 169. Use `String#byteAt`
to read either byte. Brackets like `name[0]` work on arrays and maps.

A slice first checks `0 <= start <= end <= length`, then that both ends
fall on UTF-8 code point boundaries. Even an empty slice must start at a boundary.
A slice owns just the bytes it selects, so a short label can outlive a long
line without keeping the rest of the line.

To work in Unicode code points, `import std::text` and use `text#codePoints("café")`.
It gives `["c", "a", "f", "é"]`. A letter followed by a combining accent gives
two strings. Use this for short texts. Each string [costs its bytes plus 96 bytes](#how-much-memory-a-script-gets)
and a place in the array.

`+` concatenates two strings. Each addition copies both sides. For many parts,
use `String#join`, which allocates the result once. `==` and `!=` compare
the exact bytes, without case folding or Unicode normalization.
`<`, `<=`, `>` and `>=` go by the bytes as well, so `"Z" < "a"` and `"10" < "9"` are true.

### Structs

Run [the pixel example](../examples/pixel/main.sg) with `cargo run -- run examples/pixel`.
It prints the original pixel and a copy with its colours inverted.

```sugu
struct Pixel {
    r: Int
    g: Int
    b: Int
    a: Int
}

fn invert(p: &mut Pixel) {
    p.r = 255 - p.r
    p.g = 255 - p.g
    p.b = 255 - p.b
}
```

- Declare one field per line. Each field has a unique name. A field can hold
  any type, including a struct declared later or imported from
  another module. Only public types can appear in an exported struct.
  Struct names cannot reuse a scalar or function name.
- A struct cannot contain itself, even through other types. A path through
  a value can cross up to 32 structs, including the outermost one. The whole
  value, including any padding between fields or at the end, must fit in 4,096 bytes.
- Construct a value with `Pixel(r: 12, g: 34, b: 56, a: 128)`. Give every field
  once by name. Expressions run once each, in the order written.
- Read a field with `p.r`. Assign a field of a variable with `p.r = 0`.
  Both work at any depth. For example, if a line holds two points,
  `line.to.x = line.from.x` makes the line vertical.
  Binding, assigning, passing by value or returning an ordinary struct makes an
  independent copy. Use a [move-only struct](#move-only-structs) for a single owner.
  To print a struct, pass its fields to `print`.
- `export struct` publishes the type and all its fields. After `import color`,
  use `color::Pixel` for both the type and the constructor. An alias still
  names the same type. Two modules defining identical fields define distinct types.
- An exported function can take or return any public struct it can name.
  Its interface includes the imports those types need, with their aliases.
  A caller can read the fields of a returned struct without importing its
  defining module. To name or construct the type, import that module.
  Only private functions can use private structs in their signatures.

### Move-only structs

Declare a value that can have only one owner with `move struct`. Write `move`
before a variable to hand its value to another owner.

```sugu
move struct Tile { shade: Int }

fn exchange(slot: &mut Tile, next: Tile) -> Tile {
    return replace(&mut slot, move next)
}

fn main() {
    let a = Tile(shade: 3)
    let b = move a
    a = Tile(shade: 7)
    let old = exchange(&mut a, move b)
    print(a.shade, old.shade)  // 3 7
}
```

- Write `export move struct` to publish the rule. A struct containing a move-only
  field must itself say `move struct`.
- Move a whole local or an owned parameter. The same rule applies in a
  constructor, an assignment, a call or a return, as in `return move tile`.
  Fresh values from constructors and calls already belong to the recipient.
  A copyable value takes no `move` marker.
- You can still read copyable fields and borrow any field. You cannot move a
  field or a borrowed parameter. Use `replace(&mut slot, next)` to install a
  value of the same type and receive the old one. A slot can be a nested field.
- A move happens when the argument is evaluated. Later arguments cannot use
  that variable. An earlier borrow reserves it and prevents the move.
- Assigning a new value to the whole variable makes it usable again. After
  an `if`, every branch that continues must leave a value before you can use it.
  The right side of `and` or `or` might run, so a move there counts too.
- Every outer variable that has a value when the loop starts must have one
  again on every path back to the condition. A move in the condition also
  counts on the path out of the loop.

### Arrays

An `Array<T>` has one owner even when `T` can be copied. An element can have any
value type. A struct containing an array must say `move struct`.

```sugu
test "keep the last two" {
    let xs: Array<Int> = []
    Array#push(&mut xs, 3)
    Array#push(&mut xs, xs[0] + 1)
    Array#push(&mut xs, 5)
    expect(Array#remove(&mut xs, 0), 3)
    xs[0] = 7
    expect(xs, [7, 5])
    expect(Array#len(&xs), 2)
}
```

- A literal evaluates its elements once, left to right. Without a declared
  type, the first element gives the type. `[move a, move b]` takes both owners.
  An empty `[]` needs a type from a typed `let`, assignment, parameter, field,
  return type, enclosing array element type or the actual value in `expect`.
- For an array you own, use `move xs`, `&xs` or `&mut xs` at a call. A function with a mutable borrow
  can replace the whole array. `replace(&mut xs, [])` returns the old array.
- The built-in functions need no import. An import named `Array` needs
  another name, as in `import Array as lists`. `Array#len(&xs)` gives the number
  of elements as an `Int`. `Array#push(&mut xs, value)` adds one at the end.
  `Array#insert(&mut xs, i, value)` puts the value at `i` and shifts the rest
  up one position. At the length it works like `push`. A negative index or
  one greater than the length panics with `index out of range`.
  `Array#remove(&mut xs, i)` returns the element at `i` and shifts the rest
  down one position, keeping them in order.
- Later arguments may read the array before the operation runs.
  `Array#remove(&mut xs, Array#len(&xs) - 1)` takes the last element.
  `Array#push(&mut xs, xs[0])` copies the first element before any growth
  and works only for a copyable element.
- Indices start at zero. Reading, writing or removing outside the array
  panics with `index out of range`, including for negative indices.
  Reading `xs[i]` copies a copyable element, including a whole struct.
  You may read a copyable field such as `tiles[i].spot.x` even if the tile
  itself cannot be copied. To take ownership of an element, remove it.
  `&xs[i]` reads an element for one call and `&mut xs[i]` permits a write.
  `replace(&mut xs[i], next)` gives back the old element and leaves the
  other elements in place. You cannot move an element out by index.
  A read uses the array as it stands after evaluating the indices.
- In `xs[i] = value`, evaluate the index once, then the new value. Check the
  index and write to the array as it stands after both, even if it grew or
  shrank through a call such as `xs[i()] = f(&mut xs)`. The new value
  replaces the old one before its storage is freed. The same order applies
  when writing a field, as in `tiles[i].spot.x = 3`.
- `Array#copy(&xs)` gives a new array with independent copies of the live
  elements. Assigning to the copy leaves the original unchanged. Only a
  copyable element type works, even for an empty array. To copy a row in
  an array of arrays, write `Array#copy(&rows[i])`. Copying the outer array
  is an error. A copy needs an allocator and pays for its own storage.
- `expect(xs, [1, 2])` reads the array without taking it. If there are three
  elements, the message is `length: expected 2, got 3`. When the
  lengths match, the first difference names the index, such as `[1].spot.x`.
- Replacing or discarding an array frees its storage and all the elements
  it still owns. Local owners are released when their block ends, including on
  an early return. A move hands this duty to the recipient. The interpreter
  also releases every initialized owner when a call fails. A native panic
  ends the process.
- An array holds at most 2,147,483,647 elements. A request that exceeds this
  limit or cannot obtain storage panics with `out of memory`.

The [undo example](../examples/undo.sg) edits 16 tiles and keeps the last
eight changes. Build it to run all 20,000 edits at native speed.

```sh
sugu build examples/undo.sg -o undo
./undo
```

#### Sorting, adding up and searching

```sugu
struct Person {
    name: String
    age: Int
}

test "sort people by age, then add them up" {
    let people = [Person(name: "Bo", age: 41), Person(name: "Al", age: 7)]
    Array#sortBy(&mut people, by: .age)
    expect(people[0].name, "Al")

    let ages: Array<Int> = []
    for person in &people {
        Array#push(&mut ages, person.age)
    }
    expect(Array#sum(&ages), 48)
    expect(Array#max(&ages), Some(41))
    expect(Array#find(&ages, 41), Some(1))
}
```

| Function | What it does | Elements |
| --- | --- | --- |
| `Array#sort(&mut xs)` | Puts the elements in order, smallest first | `Int`, `Float`, `String` |
| `Array#sortBy(&mut rows, by: .field)` | Puts structs in order by one field | structs, also `move struct` |
| `Array#reverse(&mut xs)` | Turns the order around | any |
| `Array#append(&mut xs, &more)` | Adds a copy of each element of `more` at the end | any that can be copied |
| `Array#sum(&xs)` | Adds them up from the left, starting with 0 | `Int`, `Float` |
| `Array#min(&xs)`, `Array#max(&xs)` | `Some` with the smallest or largest, or `None` for an empty array | `Int`, `Float`, `String` |
| `Array#contains(&xs, value)` | Whether an element equals the value, as a `Bool` | whatever `==` compares |
| `Array#find(&xs, value)` | `Some` with the index of the first such element, or `None` | whatever `==` compares |
| `Map#keys(&map)` | A new array with the keys, in the order of the map | |
| `Map#sortBy(&mut map, by: .key)`, or `.value` | Puts the entries of a [map](#sorting-a-map) in order | |

- **`append`** takes the parameters `array` and `more`, and leaves `more` as it was. You can
  lend a new array, as in `Array#append(&mut xs, &rest(line))`. Elements with a single owner can't be
  copied, so take them out and push them one by one.
- **Order.** Numbers go by value. Text goes by its bytes, so `"Z"` comes before `"a"`, and
  `"10"` before `"9"`. `min` and `max` use the same order.
- **`descending: true`** turns the order of `sort` and `sortBy` around, as in
  `Array#sortBy(&mut rows, by: .count, descending: true)`. It can be any `Bool`, and always
  has its name.
- **Equal elements keep their order** in `sortBy`, in both directions. To sort by two fields,
  sort by the less important one first.
- **`by:` takes a field** of the struct in `Array#sortBy`, or one inside it, such as `.person.age`. The dot
  stands for each element. The field must be an `Int`, `Float` or `String` that this module
  may read. The path can't lead through an array, a map or a payload. It is no value, so it
  can't be stored or given to a function of your own.
- `sum` checks each step. It panics with `integer overflow` or `float overflow`, even if later elements would bring it back.
- Sorting and reversing an array happen in place. They move elements and copy none, need no
  allocator and can't run out of memory. `Array#append`, `Map#keys` and `Map#sortBy` make storage.
- These functions are written in Sugu, and each call gets its own copy for its types. So
  whatever goes wrong inside names the place of the call. A call counts as one level of the [call depth](#runtime-behavior), and
  `sortBy` takes a few more for many rows.

### Maps

A `Map<K, V>` holds one value per key. This word count prints each word once,
in the order it first appeared.

```sugu
fn main() {
    let words = ["red", "blue", "red"]
    let counts: Map<String, Int> = Map()
    for word in &words {
        counts[word] = Map#getOr(&counts, word, 0) + 1
    }
    for word, count in &counts {
        print(word, count)
    }
    match Map#get(&counts, "green") {
        Some(n) => print(n)
        None => print("missing")
    }
}
```

This prints `red 2`, `blue 1` and `missing` on separate lines.

- `K` is `Int` or `String`. Keys compare as with `==`, including exact UTF-8 bytes
  for strings. `V` can be any value type. A map counts as one of the 32
  allowed levels of nesting.
- `Map()` creates an empty map. It needs a type from its context, like an
  [empty array](#arrays). The map has one owner even if the values can be
  copied. A struct containing one must be a `move struct`.
- `m[key] = value` inserts a missing key or replaces the value at an existing
  key. Evaluate the key once, then the value, then write to the map as it
  stands after both. Only assignment to the whole entry can insert a key.

The built-ins need no import. An import named `Map` needs an alias. The
table uses the parameter names for named arguments.

| Call | Result | Requires copyable `V` |
| --- | --- | --- |
| `Map#len(&map)` | Number of entries as an `Int` | No |
| `Map#has(&map, key)` | Whether the key is present, as a `Bool` | No |
| `Map#get(&map, key)` | `Some(value)` or `None`, of type `Option<V>` | Yes |
| `Map#getOr(&map, key, fallback)` | The value or the fallback, both of type `V` | Yes |
| `Map#remove(&mut map, key)` | `Some(value)` from the removed entry or `None` if absent, of type `Option<V>` | No |

Arguments follow the usual [evaluation order](#evaluation-order). Even
when the key is present, `getOr` evaluates the fallback once before the call.

#### Borrowing and removing values

Reading `m[key]` copies the value. For a move-only value, borrow it for a
call or remove it to take ownership. A copyable field can still be read
on its own. Moving directly out of an entry is an error.

```sugu
fn main() {
    let groups: Map<String, Array<Int>> = Map()
    groups["even"] = [2]
    Array#push(&mut groups["even"], 4)
    match Map#remove(&mut groups, "even") {
        Some(numbers) => print(Array#len(&numbers))
        None => print("missing")
    }
}
```

- A missing key panics with `key not found` on a read, a borrow or a write
  through the entry, such as `m[key].x = 1`. Use `Map#has` before borrowing
  when the key might be missing. `replace(&mut m[key], next)` also needs an
  existing key and gives back the old value.
- As for indexed array borrows, check the key before evaluating the next
  argument. Two borrows through the same map overlap even at different keys.
  Two readers may overlap. A writer needs exclusive access.
- Replacing a value releases the old one. Removing an entry releases the
  key and transfers the value. Dropping the map releases every remaining
  key and value, including on an early exit.

#### Order and cost

`for key in &m` visits the live keys in insertion order. `for key, value in &m`
also gives the value at each key. Replacing a value keeps its place. Removing
and reinserting a key puts it last. [`Map#sortBy`](#sorting-a-map) changes the order.

- Both forms evaluate the map once and borrow it for reading until the loop
  ends. The body can read `m[key]`, but cannot change or move the map or any
  of its entries. Neither form takes `&mut`.
- The names belong to the body and are read-only. They must be distinct.
  Like an [array element](#loops-over-arrays) in a loop with `&`, `value`
  names the entry itself. A copyable value gives a copy when read. Even a
  move-only value can go straight to a reader, as in `Array#len(value)`.
- Only a map takes two names. Arrays and ranges take one.
- With `n` entries, a lookup, insertion, replacement or removal compares at
  most `2 × ceil(log2(n + 1))` keys, even when the input chooses every key.
  Each comparison costs one extra unit of [fuel](embedding.md#execution-limits).
  Compare string lengths first. Equal lengths cost a further unit per
  started 64 bytes of one key. For example, a lookup among seven keys
  comparing 100-byte strings costs at most 18 extra units for the search.
  JavaScript output uses the engine's own map, which promises no such limit.
- Length takes constant time. Both loops take time proportional to the number
  of entries still present. Reading `value` needs no lookup. Reading `m[key]`
  adds one lookup.
- Storage for entries and their index is bounded by the largest number of
  entries live at once, regardless of how often keys are removed and added.
  It counts toward the interpreter's heap limit. A map holds at most
  2,147,483,647 entries. Exceeding that limit or failing to obtain storage
  panics with `out of memory`.

#### Sorting a map

`Map#sortBy` puts the entries of a map in order by their keys or their values. Loops and
`Map#keys` then go through them in that order.

```sugu
test "the most frequent word first" {
    let counts: Map<String, Int> = Map()
    for word in &["pear", "fig", "kiwi", "fig"] {
        counts[word] = Map#getOr(&counts, word, 0) + 1
    }
    Map#sortBy(&mut counts, by: .key)
    Map#sortBy(&mut counts, by: .value, descending: true)
    expect(Map#keys(&counts), ["fig", "kiwi", "pear"])
}
```

- `by:` takes `.key` or `.value` and nothing else, so no field of a value. By `.key`, the values
  can have any type, also a move-only one. By `.value`, they must be `Int`, `Float` or `String`.
- Keys and values are compared as `Array#sort` compares them. `descending: true` turns the order
  around. It can be any `Bool` and always has its name.
- Entries with equal values keep the order that they have in the map, in both directions. So
  sort by key first and by value second to have equal values in the order of their keys.
- It only changes the order. Every key keeps its value. Afterwards the map works as always:
  replacing a value keeps its place, and a new key goes last, whatever its size.
- It needs memory for a list of the entries while it sorts, but not for the values when it sorts
  by key. If that is missing, it panics with `out of memory`, and the program ends.
- `Map#sortBy` takes an entry out to put it at its place. So it refuses a type of value that
  [`Map#remove`](#borrowing-and-removing-values) refuses, because an option of it would take more
  than 4,096 bytes.

### Loops over arrays

```sugu
move struct Tile { shade: Int }

fn brighten(tiles: &mut Array<Tile>) -> Int {
    let total = 0
    for tile in &mut tiles {
        tile.shade += 1
        total += tile.shade
    }
    return total
}
```

- The array can be a variable, a field or an element, as in any borrow. Its indices and
  its length are evaluated once, before the first round. An empty array runs zero times.
- With `&`, it can also be a value without a name, as in `for word in &text#split(line, " ")`,
  `for x in &(try f())` or `for n in &[1, 2, 3]`, or a part of one, as in
  `for row in &load().rows`. It is evaluated once and belongs to the loop,
  which releases it at the end, also after `break` or `return`. A map works in the same way.
- In the body, `x` is another name for the current element. With `&`, it can only be read,
  like a `&` parameter. With `&mut`, the body may assign to it, change its fields, lend it
  with `&mut x` and replace it. Used as a value, a copyable `x` gives a copy. It can't be
  moved out of the array.
- While the loop runs, nothing else may change the array. The body can't push, remove,
  assign, replace or move it, or lend it with `&mut`, and the same goes for whatever
  contains it. Other fields beside it are free. With `&mut xs`, changes to elements go
  through `x`.
- Separate fields of `x` are disjoint, like those of a variable. While an inner loop runs
  over `&tile.dots`, the body may still change `tile.shade`, but not `tile`.
- The body can read the array in both kinds, as in `set(&mut x, xs[0])`. One call can't
  borrow `&mut x` and the array or one of its elements together.
- A loop over `x` itself reserves `x` in the same way.

### Grammar

```ebnf
file      = { import FN_END } { ( fn_decl | struct_decl | enum_decl | test ) FN_END } ;  (* FN_END: newline or end of file *)
import    = "import" IDENT { "::" IDENT } [ "as" IDENT ] ;
struct_decl = [ "export" ] [ "move" ] "struct" IDENT "{" field { field } "}" ;
field     = IDENT ":" type END ;
enum_decl = [ "export" ] [ "move" ] "enum" IDENT "{" case { case } "}" ;
case      = IDENT [ "(" type [ "," ] ")" ] END ;
test      = "test" STRING block ;
fn_decl   = [ "export" ] "fn" IDENT "(" [ params ] ")" [ "->" type ] [ needs ] block ;
needs     = "needs" "{" IDENT { "," IDENT } [ "," ] "}" ;
params    = param { "," param } [ "," ] ;
param     = IDENT ":" [ mode ] type ;
mode      = "&" [ "mut" ] ;
type      = [ IDENT "::" ] IDENT | "Array" "<" type ">" | "Result" "<" type "," type ">"
          | "Option" "<" type ">" | "Map" "<" type "," type ">" ;

block     = "{" { stmt END } "}" ;          (* END: a statement-ending newline, or before "}" *)
stmt      = let | assign | if | while | for | match | provide | return | "break" | "continue" | expr ;
provide   = "provide" "{" given { "," given } [ "," ] "}" block ;  (* only in tests *)
given     = IDENT "=" [ "&" ] expr ;
match     = "match" [ "&" ] expr "{" arm END { arm END } "}" ;
arm       = ( IDENT [ "(" IDENT ")" ] | "None" | "else" ) "=>" ( stmt | block ) ;
let       = "let" IDENT [ ":" type ] "=" expr ;
assign    = IDENT { selector } ( "=" | "+=" | "-=" | "*=" | "/=" | "%=" ) expr ;
selector  = "." IDENT | "[" expr "]" ;
if        = "if" ( expr | some ) block [ "else" ( block | if ) ] ;
some      = "let" "Some" "(" IDENT ")" "=" [ "&" ] expr ;
while     = "while" expr block ;
for       = "for" IDENT ( "in" ( expr ".." expr | mode expr ) | "," IDENT "in" "&" expr ) block ;
return    = "return" [ expr ] ;

expr      = or [ "??" expr ] [ "else" other ] ;   (* "else" only after a "try" *)
other     = "break" | "continue" | [ IDENT "=>" ] ( "return" [ expr ] | expr ) ;
or        = and { "or" and } ;
and       = not { "and" not } ;
not       = "not" not | compare ;
compare   = sum [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) sum ] ;
sum       = product { ( "+" | "-" ) product } ;
product   = unary { ( "*" | "/" | "%" ) unary } ;
unary     = ( "-" | "try" ) unary | "move" IDENT | primary { selector } ;
primary   = INT | FLOAT | string | "true" | "false" | "None" | IDENT | call | construct | array | "(" expr ")" ;
string    = STRING | '"' { CHARACTERS | "\(" expr ")" } '"' ;   (* on one line *)
construct = [ IDENT "::" ] IDENT "#" IDENT [ "(" expr [ "," ] ")" ] ;
array     = "[" [ expr { "," expr } [ "," ] ] "]" ;
call      = [ IDENT ( "#" | "::" ) ] IDENT "(" [ args ] ")" ;
args      = arg { "," arg } [ "," ] ;
arg       = [ IDENT ":" ] ( [ mode ] expr | "." IDENT { "." IDENT } ) ;
```

Precedence runs from loosest to tightest: [`??`](#another-value-for-none), `or`, `and`,
`not`, comparisons, `+ -`, `* / %`, unary `-` and `try`, then calls and parentheses. `??` is
right-associative, and binary arithmetic is left-associative. Comparisons do not chain: `a < b < c` is an error.

Nesting is limited to 200 levels. Each block, `else if`, parenthesized
expression, field read, call argument, condition, unary `-` or `not`, and binary operator
adds a level. In a chain such as `1 + 2 + 3`, each operator nests everything
to its left one level deeper, so a chain of more than about 200 operators in
one expression is rejected. Parentheses do not reset the count. Split long
expressions with `let`.

### Tests

```sugu
fn half(n: Int) -> Int {
    return n / 2
}

test "half rounds towards zero" {
    expect(half(7), 3)
    expect(half(-7), -3)
}
```

Save the example as `half.sg` and run `sugu test half.sg`.
Use `sugu test` on a file or a whole package. It prints each
failure with its place and both values, and exits with 1 if there is one. A file or
package that is only tested needs no `main`.

- `expect(actual, expected)` compares two values of one type. It compares a struct
  field by field and an array by length, then element by element. For a result
  it checks `Ok` or `Err` first, then the payload, as in `expect(first(""), Err("empty input"))`.
  For an option it checks presence first, then the value of `Some`. An enum
  compares by case, then by payload.
  The test ends at the first difference and names the full field path, such as `to.x`.
  Checking a variable or field this way leaves its owner in place.
- The expected value must be written out: a number, text, `true`, `false`, `None`, or a struct, enum, result, option or array made
  of those. To check something that has no single answer, compare it yourself, as in
  `expect(sum == total, true)`.
- `try` gives the value of a call that can fail, as in `let words = try split("a b")`. If
  there is none, the test fails at the `try` and shows the error, such as
  `` `try` got Err("empty input") ``. One test may use `try` with several error types. It
  takes no `else Err(…)` or `else None`, because a test returns nothing.
- A test without an `expect` is an error. One that finishes without reaching an `expect`
  fails.
- Each test runs alone in the interpreter, reaches nothing outside the program, and
  has 10,000,000 [units of fuel](embedding.md#execution-limits). A panic or a stop fails that
  test only. What a test prints is shown when it fails, up to 16 KiB.
- `check` also checks tests. `run`, `build`, `emit c`, `interface` and embedded scripts
  leave them out.
- `test` is special only at the top level, before a string. The names of the tests in a
  file must differ. No function, struct or enum can be called `expect`.

`test --json` prints one object: `errors` is the list `check --json` gives, `passed` is a
number, and `failed` lists the failures with `test`, `test_file`, `test_line`, `file`,
`line`, `column`, `message`, `expected`, `actual` and `output`. The first two places are
where the test stands, the others where it failed, which can be in code it calls. The two values are written as in Sugu, and `null` when
no `expect` failed.

`sugu test --faults` shows what the tests miss. It plants one small fault at a time, runs
the tests that reach it, and lists every fault that no test noticed as an edit you can try:

```text
a.sg:5:8: `n > high` can be `false` and no test fails
```

- A fault is another operator, number or text, a `not` or `-` left out, a condition that is
  always `true` or `false`, or an assignment or call left out. The `main` of a
  program gets none.
- The tests must pass first. A function that no test runs is listed once, with nothing
  planted in it.
- Some faults change nothing that anyone could see, such as `<` for `<=` where both give the
  same answer. So the list is something to look at, and an empty one is no proof that the
  tests are good.
- A test may take ten times its usual steps under a fault, plus 1,000. At most 20,000 faults
  are tried, and the result says how many were left out.
- The exit status is 1 when anything is listed. With `--json`, the object has `errors`,
  `planted`, `noticed`, `left_out`, `unnoticed` (`file`, `line`, `column`, `was`, `now`) and
  `unreached` (`file`, `line`, `column`, `function`). `now` is the exact text to put in
  place of `was`. While the code has errors or a test fails, the object is the one that
  `test --json` prints.

### Packages

A package is a directory with `main.sg` as its entry point. Every regular
`.sg` file under it defines a module. The compiler ignores symbolic links
inside the directory, and files and directories whose names start with a dot. Each directory name and the file name without `.sg`
must be a Sugu identifier. Names are case-sensitive.

For example, [`examples/pixel/main.sg`](../examples/pixel/main.sg) imports
[`color.sg`](../examples/pixel/color.sg) and calls `color#invert(&mut inverted)`.

- Imports precede all declarations. In a nested folder, `import net::http as client`
  loads `net/http.sg` under the package root. Use `client#listen(8080)` to call
  its exported `listen` function, or `http#listen(8080)` without the alias.
- Each import binds one name in its file. No other import, struct, enum or function in that
  file may have the same name. A parameter or variable may, as in
  `fn clean(text: String) -> String { return text#trim(text) }`, because `text#` and
  `text::` always mean the module.
- Only `export fn` makes a function callable from another module. A call
  within the same file needs no qualifier. Modules may import each other.
- `check` checks every source in the directory tree, including new modules
  that nothing imports yet. `run` checks and runs the program reachable
  from `main.sg` through imports.
- A folder inside the package that has a `main.sg` of its own is another package. `check`,
  `test`, `fmt` and `interface` leave it out, and no import leads into it. Name it to check
  it, as in `check examples/bayer`. So an old copy of a program can stay in `old/`. In a
  folder without a `main.sg`, such as `examples`, `fmt` formats everything below.
- `check`, `run`, `test`, `build` and `emit` treat a `main.sg` with local imports or
  exports like its folder, so `check main.sg` also checks every source beside it.
- `check` and `test` on another file with local imports or exports look at the whole
  program it belongs to, so `check net/http.sg` shows what its callers need, too. That's the
  one with the nearest `main.sg`. `run` and `build` need the folder or `main.sg`.
- Any other file is standalone. It can import the [standard library](#standard-library).
  An embedded script can also import [host modules](embedding.md#host-modules).
  Neither can export declarations.

### Standard library

Modules whose names start with `std::` ship inside the compiler. Every program can import
them, also a single file or an embedded script, and it contains only the modules it imports.

```sugu
import std::math

fn main() {
    print(math#clamp(300, low: 0, high: 255))  // 255
}
```

- `sugu interface std` lists the library modules and their declarations.
  `sugu interface std::json` shows one module. In
  `fn decode(source: String) -> Result<T, Error>`, `T` is the
  [type the caller asks for](#reading-json).
- `std::math` has `min`, `max`, `clamp` and `abs`.
- `std::input` has [`line` and `all`](#reading-lines).
- `std::files` has [`read`](#reading-a-file),
  [`list`](#listing-a-folder), [`walk`](#everything-below-a-folder), and [`create` and `overwrite`](#writing-a-file).
- `std::process` has [`run`](#starting-programs).
- `std::path` has [`join`, `normalize`, `name`, `parent` and `extension`](#working-with-paths).
- `std::json` [reads JSON](#reading-json) and [quotes strings for writing JSON](#writing-json).
- `std::text` has `startsWith`, `endsWith`, `contains`, `find`, `findFrom`, `split`,
  [`codePoints`](#strings), `splitOnce`, `lines`, `trim`, `replaceAll`, `parseInt` and
  `parseFloat`. Searches compare exact bytes, like `==`.
- No package can have a module called `std`, or a folder of that name with `.sg` files.
- A panic inside the library names its module as the place, as in `at std::math:45:16`.

#### Working with paths

To read a line like `file=photos/été.png`, split it at the first `=`. Any later
`=` stays in the file name.

```sugu
import std::path
import std::text

fn main() {
    match text#splitOnce("file=photos/été.png", separator: "=") {
        Some(parts) => print(parts.before, path#name(parts.after))  // file été.png
        None => print("missing separator")
    }
}
```

`text#splitOnce` gives `Some(Parts)` with the strings `before` and `after`. Either can be
empty. An empty separator or one that doesn't occur gives `None`.

| Call | Result |
| --- | --- |
| `path#join("photos", "été.png")` | `"photos/été.png"` |
| `path#join(".", "été.png")` | `"été.png"` |
| `path#join("", "été.png")` | `"été.png"` |
| `path#normalize("photos//./raw/../été.png")` | `"photos/été.png"` |
| `path#normalize("photos/../../été.png")` | `"../été.png"` |
| `path#normalize("//../photos/")` | `"/photos"` |
| `path#name("photos/été.png")` | `"été.png"` |
| `path#parent("photos/été.png")` | `Some("photos")` |
| `path#parent("été.png")` | `None` |
| `path#extension("backup.tar.gz")` | `Some("gz")` |

The last `/` separates the parent and name. The last dot in the name starts the
extension. A name without a dot, or with its last dot at either end, has no extension.

For `"."` (the [root of the allowed folder](#listing-a-folder)) or `""`, `join` returns the
name unchanged. Otherwise it puts one `/` between the parts as written. Only
[file operations](#reading-a-file) check the path. For example, `path#join("photos", "/a")`
gives `"photos//a"`, which `files#read` refuses.

`normalize` removes empty parts and `.`. Each `..` cancels the last ordinary part, if any.
A relative path keeps any remaining `..` and gives `"."` if nothing is left, even for `""`.
An absolute path keeps one leading `/` and stops at the root. The function only looks at
the text. If `a` is a symbolic link, another program may follow it and reach a different
file through `a/../b` than through `b`. Sugu's file operations follow no links.

#### Reading JSON

To read a known shape, give the result a type. This function reads a list of
issues and prints their titles.

```sugu
import std::json

struct Issue {
    title: String
    body: Option<String>
}

fn titles(source: String) -> Result<Nothing, String> {
    let rows: Array<Issue> = try json#decode(source) else e => Err(e.reason)
    for row in &rows {
        print(row.title)
    }
    return Ok()
}
```

`json#decode(source)` gives a `Result<T, json::Error>`. A declared variable,
return type or parameter supplies `T`, including through `try`. The reader
accepts strings, booleans, integers, floats, arrays, maps with string keys,
structs and options. A struct needs every declared field except options and
ignores extra keys. An absent field or `null` gives `None` for an option.
A struct also reads a list, such as `["bay", 4]`, whose items are
[its fields in order](research/json-decode.md#a-list-for-a-struct).
The last occurrence of a key wins. A syntax error anywhere takes precedence.

For `[{"title":7}]`, `e.reason` is `$[0].title: expected String, got number`
and `e.at` is 10, the byte offset of the 7. A missing field points at its
object's closing brace. See the [complete rules](research/json-decode.md).

Use `json#parse` to check fields as you go or to read a key such as `"move"`
that Sugu reserves as a keyword. Here a missing title and invalid JSON give
different messages.

```sugu
import std::json

fn titles(doc: &json::Document) -> Option<Array<String>> {
    let rows = try json#items(&doc, doc.root)
    let found: Array<String> = []
    for row in &rows {
        Array#push(&mut found, try json#stringField(&doc, row, "title"))
    }
    return Some(move found)
}

fn main() {
    match json#parse("[{\"title\":\"First\"},{\"title\":\"Second\"}]") {
        Ok(doc) => match titles(&doc) {
            Some(names) => print(String#join(&names, ", ")) // First, Second
            None => print("expected a list of issues with titles")
        }
        Err(e) => print("invalid JSON at byte", e.at, e.reason)
    }
}
```

`json#parse(source: String) -> Result<Document, Error>` reads one complete JSON value.
An error gives the zero-based byte offset `at` and a short `reason`. Parsing accepts
up to 128 nested arrays and objects. It rejects comments, trailing commas, extra input,
unescaped control characters and unpaired UTF-16 surrogates in `\u` escapes.

Start at `doc.root`. A `json::Value` is copyable and has six cases. You can `match`
on `Null`, `Boolean(b)`, `Number(spelling)`, `Text(s)`, `List(i)` or `Object(i)`.
The last two hold indexes into the document that owns the containers. Pass those
values back to the same document. The document itself is move-only.

Each lookup below returns `Some` of the result, or `None` for the wrong kind,
a missing field, an index out of range or a number that doesn't fit. A field
whose value is `null` gives `Some(json::Value#Null)`.

| Call | Result inside `Some` |
| --- | --- |
| `json#field(&doc, v, "title")` | the field as a `Value`. The last occurrence of a key wins. |
| `json#stringField(&doc, v, "title")` | the decoded `String` in the field |
| `json#intField(&doc, v, "count")` | the field as an `Int`, with the same rules as `int` |
| `json#arrayField(&doc, v, "labels")` | an independent `Array<Value>` of the field's elements in order |
| `json#keys(&doc, v)` | an `Array<String>` of distinct keys in order of first appearance |
| `json#at(&doc, v, 0)` | the first element as a `Value` |
| `json#items(&doc, v)` | an independent `Array<Value>` of the elements in order |
| `json#string(v)` | the decoded `String` |
| `json#boolean(v)` | the `Bool` |
| `json#number(v)` | the exact number as a `String`, useful for large IDs |
| `json#int(v)` | an `Int` for a number written without a fraction or exponent |
| `json#float(v)` | the number rounded to a `Float` |

**Numbers beyond 32 bits.** An `Int` ends at 2147483647. IDs and times in milliseconds are
often larger. Keep an ID as text with `json#number`, because it only has to stay the same.
Read a time as a `Float`, which holds every whole number up to 2^53 exactly. That is
enough for milliseconds, but not for nanoseconds.

```sugu
import std::json

struct Job {
    started: Float
    ended: Float
}

fn seconds(source: String) -> Result<Float, String> {
    let job: Job = try json#decode(source) else e => Err(e.reason)
    return Ok((job.ended - job.started) / 1000.0)
}

fn id(source: String) -> Option<String> {
    let doc = try json#parse(source) else None
    return json#number(try json#field(&doc, doc.root, "id"))
}

test "a job" {
    let source = "{\"id\":53054879138,\"started\":1767225600000,\"ended\":1767225601500}"
    expect(seconds(source), Ok(1.5))
    expect(id(source), Some("53054879138"))
}
```

Empty arrays and objects give `Some([])` for `items` and `keys` respectively.

#### Writing JSON

Sugu has no general `json#encode`. Use `json#quote(text)` for string values and
object keys that come from data. It adds the surrounding quotes and escapes
double quotes, backslashes and control characters. Write numbers without quotes.

This program prints `{"Fiction":{"count":2,"titles":["Dune","Emma"]}}`.
`String#join` puts commas between the quoted titles. With no books, the
`titles` field is `[]`.

```sugu
import std::json

fn shelf(name: String, titles: &Array<String>) -> String {
    let quoted: Array<String> = []
    for title in titles {
        Array#push(&mut quoted, json#quote(title))
    }
    let items = String#join(&quoted, ",")
    let count = Array#len(titles)
    return "{\(json#quote(name)):{\"count\":\(count),\"titles\":[\(items)]}}"
}

fn main() {
    print(shelf("Fiction", &["Dune", "Emma"]))
}
```

To write a mixed array such as `["shelf","Fiction",2]`, change the return
line to `return "[\"shelf\",\(json#quote(name)),\(count)]"`.

### Arguments and input

This script counts what stands before the first space of each input line. Blank and
indented lines count under `""`. It fails when a line starts with the word `error`.

```sugu
import std::input
import std::text

fn main(args: Array<String>) -> Int {
    let counts: Map<String, Int> = Map()
    while true {
        let line = try input#line() else break
        let word = text#split(line, " ")[0]
        counts[word] = Map#getOr(&counts, word, 0) + 1
    }
    for word, count in &counts {
        print(word, count)
    }
    if Map#has(&counts, "error") {
        printError("found errors")
        return 1
    }
    return 0
}

test "counts errors" {
    provide {Input = "error a\nok b\nerror c\n"} {
        expect(main([]), 1)
    }
}
```

```sh
make 2>&1 | sugu errors.sg
```

#### Starting and ending

- `main` takes nothing, or one `Array<String>` by value. It gets every argument after
  `PATH`, or after the name of a native program, in order and unchanged. Arguments that
  start with `-` belong to the program too, so options for `sugu` come before `PATH`. The
  name of the program isn't among them.
- If `main` takes nothing, any argument stops the program before it starts, with a message
  on stderr and status 2.
- `main` returns nothing, which exits with 0, or an `Int` from 0 to 255 as the exit status.
  Any other number panics with `exit status out of range`.
- `main` can also return `Result<Nothing, String>`. `Ok()` exits with 0. `Err(message)` writes
  the message and a line end to stderr, like `printError`, and exits with 1. With
  [`else`](#another-error-for-try), a script needs just one line for each step that can fail.
  Only the start of the program does this. A call to `main` gives the result.
- `Result<Int, String>` is for a `main` that chooses its status. `Ok(status)` exits like a
  returned `Int`. `Err(message)` writes the message in the same way and exits with 2, so 1
  stays free for what the script found, as in `grep` and `diff`.
- A test can call `main` like any other function. It gets the return value directly,
  without printing an error or checking the exit status.
- `printError(…)` takes the same values as `print` and writes them to stderr. Everything
  printed before appears first.
- When the reader of the output has closed it, as `head` does, the next write ends the
  program without a message, with status 141. Any other failure to write ends it with a
  message on stderr and status 1. Neither is a panic.

#### Reading lines

`input#all()` reads the rest of standard input into a `String`, keeping every line ending.
It waits for the end of the input. If you already read a line with `input#line()`, the
string starts just after that line. At the end, `all()` gives `""` and `line()` gives `None`.

`input#line()` gives the next line without its ending.

- A line ends with `\n` or `\r\n`, which isn't part of the result. A lone `\r` is an
  ordinary character. The last line counts even without a line end. These are the lines
  that `text#lines` gives for the same text.
- An empty line is `Some("")`. Empty input gives `None` at once.

Both calls follow these rules.

- Bytes that aren't valid UTF-8 become `\u{FFFD}` (�), one for each longest invalid part, as
  browsers do. The same holds for arguments. Zero bytes are kept.
- What was printed before is visible before the program waits for input.
- Reading more than a `String` can hold, or than the memory limit allows, panics with
  `out of memory`. A failure to read panics with `cannot read input`.

#### What a function needs

A service is something outside the program that a function uses. There are four so far:
`Input`, `FileRead` and `FileWrite` for [files](#files), and `Programs` for
[starting programs](#starting-programs).

- `needs {Input}` after the result says that a function uses it, also through the functions
  it calls. `input#line` is declared as `fn line() -> Option<String> needs {Input}`.
- An `export fn` that needs a service must say so. Another function may, and the checker works it
  out if it doesn't. Naming a service that the function doesn't need is an error, as is an
  unknown name or the same name twice.
- `sugu interface` prints it. Adding it to an exported function is a change that callers
  have to answer for in their own signature.
- `needs` and `provide` are ordinary names everywhere else.

#### Who provides it

- `sugu run`, `sugu PATH` and native programs provide the standard input to `main`, because
  whoever starts them chose what it is.
- A [host that embeds Sugu](embedding.md) offers input or doesn't. A call to a function that
  needs it is refused before any of its code runs if the host doesn't. Only the called
  function counts, so a script that also contains a function that reads can still be used.
- In a test, `provide {Input = text} { … }` gives `text` to everything called inside the
  block, as if it were the whole standard input. The text is evaluated once, before the
  block. What isn't read is dropped at the end, and an inner `provide` replaces an outer one
  until its own end. `provide` can only stand in a test.
- A test that uses a service outside `provide` is an error, so no test waits for a terminal
  or depends on files.
- Under `--no-alloc`, both input calls and a `main` with arguments are refused, because the
  text and the array need storage.

### Files

A program can read files in one folder that it was allowed to use. This one lists the
errors that are in the second log and not in the first.

```sugu
import std::files
import std::text

fn main(args: Array<String>) -> Int {
    if Array#len(&args) != 2 {
        printError("give the names of two logs")
        return 2
    }
    match compare(args[0], args[1]) {
        Ok(new) => return new
        Err(reason) => match reason {
            Missing => printError("there is no such file")
            Disallowed => printError("that file name or link isn't allowed")
            else => printError("cannot read it")
        }
    }
    return 2
}

/// Prints every new error once. Gives 1 if there is one.
fn compare(before: String, after: String) -> Result<Int, files::ReadError> {
    let known: Map<String, Bool> = Map()
    let old = text#lines(try files#read(before))
    for line in &old {
        known[line] = true
    }
    let found = 0
    let new = text#lines(try files#read(after))
    for line in &new {
        if text#contains(line, part: "error") and not Map#has(&known, line) {
            print(line)
            known[line] = true
            found = 1
        }
    }
    return Ok(found)
}

test "only new errors count" {
    let files: Map<String, String> = Map()
    files["old"] = "error a\n"
    files["new"] = "error a\nerror b\n"
    provide {FileRead = &files} {
        expect(compare("old", "new"), Ok(1))
        expect(compare("old", "old"), Ok(0))
        expect(compare("old", "none"), Err(files::ReadError#Missing))
    }
}
```

```sh
sugu --read logs compare.sg monday.log tuesday.log
```

#### Reading a file

`files#read(name)` gives the whole file as text. It is declared as
`fn read(name: String) -> Result<String, ReadError> needs {FileRead}`.

| `ReadError` | When |
| --- | --- |
| `Disallowed` | the name breaks a rule below, or leads through a symbolic link |
| `Missing` | there is nothing with this name, also when a part before the last isn't a folder |
| `NotAFile` | the last part is a folder, or something else that isn't a regular file |
| `TooLarge` | it has more than 67,108,864 bytes |
| `NotText` | it isn't valid UTF-8 |
| `Failed` | anything else, such as a file that this user can't open |

- A name is relative to the allowed folder and has one or more parts between `/`. A part
  that is empty, `.`, `..` or longer than 255 bytes is disallowed, and so is a zero byte. So `/etc/hosts`, `a//b`,
  `a/` and `../a` all give `Disallowed`, before anything is looked up.
- The text has exactly the bytes of the file, with its line ends and zero bytes.
- Every call reads again. A file that changes at the same time can give parts of both
  versions. Bytes are counted as they arrive, so one that grows can still give `TooLarge`.
- The size comes first. A file that is too large gives `TooLarge` even if it isn't UTF-8,
  and `NotText` means that the whole file was read.
- The text counts toward the [heap limit](#how-much-memory-a-script-gets) like a
  line of input. A test shares the text in its map of files at no extra cost.
- Arguments are always UTF-8, so a program can't be given a file name that isn't. The `�`
  that stands for wrong bytes only finds a file that has `�` in its name.

#### Writing a file

[`examples/keep.sg`](../examples/keep.sg) saves the errors of a build in a new report.
Create the `reports` folder first.

```sh
make 2>&1 | sugu --write reports examples/keep.sg today.txt
```

There are two functions, so a script always says whether an old file may be lost.

| | There is no such file | There is one |
| --- | --- | --- |
| `files#create(name, text)` | makes it | `AlreadyExists`, and the file stays as it is |
| `files#overwrite(name, text)` | makes it | has the new text afterwards |

Both are declared with `(name: String, text: String) -> Result<Nothing, WriteError> needs
{FileWrite}`.

| `WriteError` | When |
| --- | --- |
| `Disallowed` | the name breaks a [rule for names](#reading-a-file), or a folder in it is a symbolic link. For `overwrite` also if the file itself is one. Also if it would land in the cache of Sugu |
| `Missing` | a folder in the name doesn't exist. No folder is made |
| `AlreadyExists` | only for `create`: something has this name, also a folder or a link |
| `NotAFile` | only for `overwrite`: it is a folder, or something else that isn't a regular file |
| `TooLarge` | the text exceeds 67,108,864 bytes (64 MiB), even with a larger heap limit |
| `Failed` | anything else, such as a full disk or a file that this user can't change |

- Anyone who opens the file sees all of the old text or all of the new one, also when the
  write fails or the program is stopped. The new text first goes into a hidden file beside
  it, which then takes the name in one step.
- This is no promise about a power failure. The system may write to the disk later.
- A program that is stopped in the middle, also with Ctrl-C, can leave the hidden file
  behind. Its name starts with `.sugu-`. A write that fails removes it.
- `overwrite` keeps the owner, group, permissions and access list of the old file. If it
  can't, such as for a file of another user, it gives `Failed` and the file stays. The
  same goes for a file with special bits, such as those of `sudo` that let it run as its
  owner. A file that is read-only stays too, even if the folder would allow replacing it. Other hard links
  to the old file keep the old text.
- If two programs overwrite a file at the same time, the last one wins.
- A disk without hard links, such as many USB sticks, gives `Failed` for `create`.
- Nothing can delete, rename or append yet.
- Sugu's own [cache](#commands) is closed to scripts, also if it lies in the folder of
  `--write`, because Sugu runs what is in there. A write into it gives `Disallowed`. This
  covers the default place and the one that `XDG_CACHE_HOME` names when the script starts,
  but not one that only another start uses.
- Writing needs a folder whose folders above can all be searched. Otherwise each write gives
  `Failed`.

#### Listing a folder

[`examples/count.sg`](../examples/count.sg) counts files in a folder and its
subfolders. Run it with `sugu --read docs examples/count.sg`.

`files#list(folder: String) -> Result<Array<Entry>, ListError> needs {FileRead}` gives what
lies directly in a folder. An `Entry` has a `name: String`, which is only the last part, and a
`kind: Kind`:

| `Kind` | What it is |
| --- | --- |
| `File` | a regular file, so `read` may open it |
| `Folder` | a folder, so `list` may look into it |
| `Link` | a symbolic link, wherever it leads. Neither `read` nor `list` follows it |
| `Other` | anything else, such as a named pipe |

| `ListError` | When |
| --- | --- |
| `Disallowed` | the name breaks a [rule for names](#reading-a-file), or leads through a symbolic link |
| `Missing` | there is nothing with this name, also when a part before the last isn't a folder |
| `NotAFolder` | the last part is a file or something else |
| `BadName` | something in the folder has a name that isn't UTF-8 or has more than 255 bytes, so no other function here could take it |
| `Failed` | anything else, such as a folder that this user can't look into |

- **`"."` stands for the allowed folder itself,** as the whole folder argument to `list` or `walk`. For
  `read`, `create` and `overwrite` it stays disallowed, and so does `./a` everywhere.
- The entries are in the order of the bytes of their names, on every system. Names that
  begin with a dot are among them, but never `.` and `..`.
- `BadName` hides nothing: a script that got a list has seen everything. Rename the file, or
  move it out of the folder.
- Something that comes, goes or changes while the folder is read may be in the list or not.
  Each kind is what it was at that moment, and `read` checks again.
- `list` looks at one folder and follows no links. To go deeper, call it again
  for each subfolder or use [`walk`](#everything-below-a-folder).
- `--read FOLDER` allows it. Whoever may read every file by its name may know the names, too.
- A list that is too large for the memory of the script panics with `out of memory`.
- In a test, the names in the map make the folders: `notes/old/c.txt` gives a folder `notes`
  with a folder `old` in it. A name that is in the map itself is a file. An empty map still
  has the allowed folder, so `list(".")` gives `Ok([])`. There are no other empty
  folders, no links and no other kinds, and names that `read` would refuse don't show up.
- An app offers it with a function of its own beside the one for [reading](embedding.md).
  Without one, `list` gives `Failed`.

#### Everything below a folder

`files#walk` goes through a folder and all folders below it. This script lists the Markdown files.

```sugu
import std::files
import std::text

fn main() -> Result<Nothing, String> {
    let all = try files#walk(".", skip: &[".git"]) else e => Err("cannot list " + e.folder)
    for found in &all {
        if found.kind == files::Kind#File and text#endsWith(found.name, ".md") {
            print(found.name)
        }
    }
    return Ok()
}
```

`files#walk(folder: String, skip: &Array<String>) -> Result<Array<Found>, WalkError> needs {FileRead}`
gives a `Found` for each entry, with a `kind: Kind` and a `name: String`. That name starts at the
allowed folder, as in `notes/old/c.txt`, so `read`, `list` and `overwrite` take it as it is.

- Each folder stands before what is in it. Otherwise the order is that of `list`.
- A folder whose own name is in `skip` is left out, with everything in it, wherever it is. Files
  and links with such a name stay. The folder that `walk` starts in is never skipped, and isn't
  in the result.
- A link is in the result, and `walk` doesn't follow it.
- If one folder can't be listed, there is no result. The `WalkError` has the name of that `folder`
  and, as its `reason`, the `ListError`.
- `walk` looks at the whole tree before it returns and keeps all of it in memory. To stop early, or
  to choose by what is in a folder, call [`list`](#listing-a-folder) for one folder at a time.
- For permission, tests and apps, the same applies as for `list`.

#### Staying inside the folder

- The folder is opened once, before the program starts. The way to it may lead through
  links, because whoever starts the program chose it. This user must be allowed to list it,
  and the folders inside, also for writing.
- Each part of a name is opened from the folder that the part before it opened. A symbolic
  link is never followed, not even one that stays inside.
- A folder that was reached this way stays readable and writable for that call, also when
  someone moves it elsewhere in the meantime. The file is then where the folder went. Hard
  links and mounted folders inside count as part of the
  allowed folder.
- A named pipe or a device is refused without waiting for it. It is opened for a moment to
  see what it is, which a program at the other end of a pipe can notice.

#### Who allows it

- `sugu --read FOLDER PATH` and `sugu run --read FOLDER PATH` allow one folder. The option
  comes before `PATH` and stands at most once. A folder that can't be opened stops the
  program before it starts, with status 2.
- Nothing in a program can choose the folder, except its first line. `#!/usr/bin/env -S sugu
  --read /` works when the file is started by its name, like any other command there. Look
  at that line before you start a script from somebody else that way.
- Without the option, a program whose `main` needs `FileRead` doesn't start. The message on
  stderr says how to allow it, and the status is 2.
- A native program reads from the folder it was started in. All its arguments are its own,
  also `--read`. The rules above hold for `files#read`, but they don't confine a native
  program. Run one only if you trust it.
- A [host](embedding.md) offers files or doesn't, as for input. It gets a name only after
  the rules for names, and what it returns has the same size limit.
- In a test, `provide {FileRead = &files} { … }` gives a `Map<String, String>` from names to
  texts. The same rules for names and size hold, and a name that isn't in the map is
  `Missing`. With `FileRead` alone, nothing can change the map inside the block. `provide {Input = text, FileRead =
  &files} { … }` gives both, and each service stands at most once.
- Writing works the same way with `--write FOLDER` and the service `FileWrite`. It is a
  permission of its own. `--write` doesn't allow reading, both can name the same folder or
  two different ones, and each stands at most once, in any order.
- `--no-write` starts a program that writes without giving it any folder. The script's own
  `create` and `overwrite` calls always give `Disallowed`, and nothing is opened. Use it for a
  preview. Programs allowed with `--run` keep their usual access, so they can still change
  files. It doesn't go together with `--write`.
- A folder is a real limit only if nothing in it is trusted by others. A script that may
  write where programs, settings or a `.git` folder are can change what they do. Give it a
  folder for its results.
- Native programs write to the folder they were started in, and a host offers writing or
  doesn't.
- In a test, `provide {FileWrite = &mut files} { … }` writes into the map, and the test can
  look at it after the block. Inside the block, the test itself can't use the map. If
  `FileRead = &files` in the same `provide` names the same variable, the block reads what it
  wrote. Two different maps stand for two folders. A map has no
  folders of its own, so `a/b` needs no `a`.

### Starting programs

[`examples/changed.sg`](../examples/changed.sg) counts the lines of `git status --short`.
Its test supplies two sample responses from Git.

```sh
sugu --run git examples/changed.sg
sugu test examples/changed.sg
```

`process#run(name: String, args: Array<String>) -> Result<Output, RunError> needs {Programs}`
starts a program, waits until it has ended and gives an `Output`:

| Field | Value |
| --- | --- |
| `status: Int` | 0 to 255 as the program chose it, mostly 0 for success. If a signal ended it, the signal's number with a minus, such as -9 |
| `stdout: String`, `stderr: String` | everything that it wrote to each. Bytes that aren't UTF-8 become `�`, as in [lines of input](#reading-lines) |

A status other than 0 is no `RunError`, because the program did run. These are:

| `RunError` | When |
| --- | --- |
| `NotAllowed` | the script wasn't started with this name |
| `BadArgument` | an argument contains a NUL character, which no program can receive |
| `TooLarge` | both outputs together went past 16,777,216 bytes. The program was killed |
| `Failed` | the system couldn't start it, such as with more arguments than it allows, or a text file without a first line like `#!/bin/sh`. macOS runs such a file with `/bin/sh` |

- **There is no shell.** Each text in `args` arrives as one argument, exactly as it is, also with
  spaces, quotes or `*`, and also when it is empty. So a file name never becomes a command.
- The program gets the folder that the script was started in, the whole environment of whoever
  started it, and an empty input. The environment can include secrets, such as access tokens.
  The script can't ask for it directly, but it sees whatever a program prints, and programs
  such as `env` print all of it.
- The input is empty, but a program can still ask you something in your terminal, as `ssh` does
  for a password.
- What the script printed before is written out before the program starts. The outputs of the
  program go only to the script.
- `run` waits until the program has ended and both its outputs are closed. If it leaves
  something in the background that still holds them, `run` waits for that too. There is no
  time limit. Ctrl-C reaches both the script and the program.
- Too much output is the exception. Then `run` stops reading, kills the program and gives
  `TooLarge` as soon as the program itself has ended. What it started may go on, and nothing
  waits for that. The limit counts the bytes as the program wrote them.
- Text that is within the limit but doesn't fit into the memory of the script panics with
  `out of memory`, as for a line of input.

#### What the permission gives away

**A program that you allow can do everything that you can.** `--read` and `--write` limit only
the script. `sugu --run git --read docs script.sg` can still reach any file through `git`, and
the network too, because the script chooses the arguments. Many programs start others, so one
name can stand for all of them. Allow a program only if you would also let the script's author
use it at your keyboard.

- `--run NAME` looks the program up in the folders of your `PATH`, once, before the script starts.
  Folders in it that don't begin with `/` are ignored. `--run NAME=/PATH/TO/PROGRAM` names one
  directly, by its full path. From then on the script knows only the name.
- The option stands once for each program, before the path of the script. A program that isn't
  there or that you can't run is a mistake in the command, with status 2.
- If the program lies in the folder of `--write`, by whatever way, the script doesn't start.
  It could replace the program with another one. This is about the program itself and not
  about what it loads or reads, such as the interpreter behind its `#!` or a `Makefile`. If
  you mounted its folder a second time below the folder of `--write`, that isn't noticed.
- A script whose `main` needs `Programs` doesn't start without the option, and says so.
- A native program has no such options. It looks a name without `/` up in the `PATH` of its own
  environment, at each call, and anything else is `NotAllowed`. It can do everything that its user can anyway.
- An app offers programs with a function, as for [files](#who-allows-it), and decides itself what a
  name means. Without one, calls that need them are refused. The editor on the website has none.
- **In a test, no program ever starts.** `provide {Programs = &calls} { … }` gives an
  `Array<process::Call>`. A `Call` is a `move struct` with the fields `name`, `args` and
  `result`. Each `run` must match the next call in name and every argument, and
  gets its `result`. A different, extra or missing call fails the test. The message names it.

### Declarations and names

- A program needs a [main function](#starting-and-ending) in its entry file.
- Function names are unique within each module. Functions, structs and enums cannot
  redefine `print`, `printError`, `replace`, `expect`, `Ok`, `Err`, `Some` or `Map`.
- Functions may call each other in any order, including recursively.
- A call names a function, a struct or an enum case with a payload. Variables have a separate namespace.
- Parameters and `let` bindings are mutable except for read-only parameters (`&T`).
  A `let` is visible from the next statement to the end of its block.
- A variable name cannot be declared while another variable with that name is
  visible. Sibling blocks may reuse a name.
- A `let` without a type takes the type of its value.

### Statements

- `let name = value` and `let name: Type = value` declare and initialize a
  variable.
- `name = value` assigns a variable of the same type.
- `name += value` is `name = name + value`, and the same goes for `-=`, `*=`, `/=` and `%=`.
  The left side can also be a field, an element or a map entry, as in `counts[word] += 1`.
  Its indices and keys are evaluated once, then the old value is read, then the right side
  is evaluated, and the result is written like in an ordinary assignment. So the entry must
  exist, and a missing key panics with `key not found`. If the right side changes the same
  list or map, the write finds the place again: a list that became too short panics, and an
  entry that was removed comes back. There is no `++`.
- Only a call or `try` can stand alone as a statement, also as the single statement of a `match`
  arm. Its value is discarded, except that a [result](#recoverable-failures) must be handled.
  Any other expression there is an error, and so is making a struct, a map or an enum value that
  nothing uses.
  Parentheses change nothing. So a line that starts with `-` can't lose the end of the
  expression before it.
- `if` and `while` conditions must be `Bool`. Each `if` and `while` body is its own
  block scope.
- `for i in 0..n` runs its body with `i` as 0, 1 and so on, up to but not including `n`.
  It evaluates both ends once, before the first round. If the first isn't smaller than
  the second, the body never runs. `i` belongs to the body, which gets a fresh one each
  round, so changing it changes nothing about the loop.
- `for x in &xs` runs its body once for each element of an array, in order, and
  `for x in &mut xs` also lets the body change them. See
  [loops over arrays](#loops-over-arrays).
- `for key in &m` visits keys in the [map's current order](#order-and-cost).
  `for key, value in &m` visits each key with its value.
- A [borrowed name](#calls) needs no second `&` in a read loop. For example,
  inside `for row in &rows`, use `for n in row` to read each number.
  Always write `&mut` to change array elements.
- `break` leaves the innermost loop, and `continue` goes on with its next round. In a
  `for` loop the counter, element or key still moves on. Both release what the blocks they
  leave own. A variable that was moved on the way to a `break` counts as moved after the
  loop, and before a `continue` it needs a new value like at the end of the body.
  What follows either in the same block never runs, so a `break` or `continue` there
  changes nothing. Neither takes a value or a label.
- `return value` returns from a function with a return type; `return` alone
  returns from a function without one. A function with a return type must
  return on every path. The check is structural: a path returns when it ends
  in `return`, or in an `if` or `match` whose branches all return. A loop never
  counts, so `while true { return 1 }` still needs a `return` after it.

### Expressions

| Operators | Operands | Result |
| --- | --- | --- |
| `+ - * / %` | two `Int` or two `Float` | the same type |
| `+` | `String`, `String` | `String` |
| unary `-` | `Int` or `Float` | the same type |
| `< <= > >=` | two `Int`, two `Float` or two `String` | `Bool` |
| `== !=` | two `Int`, two `Float`, two `Bool`, two `String` or two values of the same copyable [enum](#enums) without payloads | `Bool` |
| `and or` | `Bool`, `Bool` | `Bool` |
| `not` | `Bool` | `Bool` |
| [`??`](#another-value-for-none) | `Option<T>`, `T` | `T` |

Arithmetic is checked. For `Float`, see [decimal numbers](#decimal-numbers). For `Int`, `+`, `-`, `*`, and unary `-` panic with `integer overflow`
when the true result does not fit in `Int`. `/` and `%` truncate toward zero; a
zero divisor panics with `division by zero`. `-2147483648 / -1` panics with
`integer overflow`, and `-2147483648 % -1` is `0`. Arithmetic on literals is not
folded at compile time, so `2147483647 + 1` compiles and panics when it runs.

### Calls

A function call gives one argument per parameter. Arguments are
positional, named (`name: value`), or a positional prefix followed by named
arguments. Positional arguments fill parameters in order; each named argument
fills the parameter with that name. Every parameter must be filled exactly once.
Default values are not supported.

The parameter and argument must agree on how to pass a value.

| Parameter | Argument | What the function can do |
| --- | --- | --- |
| `p: Pixel` | `pixel` | Change its own copy. |
| `t: Tile` | `move tile` | Own the move-only tile. |
| `p: &Pixel` | `&pixel` | Read the caller's pixel. |
| `p: &mut Pixel` | `&mut pixel` | Read, change or replace the caller's pixel. |

Borrow a variable, field or indexed element, as in `invert(&mut pixels[i])` or
`swap(&mut pixel.r, &mut pixel.b)`. With `&`, an argument can also be a value without a name, as
in `String#join(&["a", "b"], "-")` or `Array#len(&text#split(line, ","))`, or a part of one, as in
`Array#len(&load().rows)`. It is evaluated in its
turn, and released when the statement ends, also if a later argument fails with `try`.
For a function of `Array` or `Map`, such an array or map stands first.
A borrow at a call lasts for that call. A name already borrowed can go straight
to a reader. For `xs: &Array<Int>` or `xs: &mut Array<Int>`, both
`Array#len(xs)` and `Array#len(&xs)` read the same array. The same rule applies
to array elements and map values named by a loop, and to payloads borrowed
with `match &v` or `if let Some(xs) = &v`.

Only the name itself can omit `&`. Write `Array#len(&row.cells)` or
`Array#len(&rows[i])` even when `row` or `rows` is borrowed. Map keys and
range counters are copies. Always write `&mut` to allow changes. Reading
a borrowed name of copyable type as a value makes a copy. A borrow itself
cannot be stored or returned.

Each value argument keeps the value it had when evaluated. In
`print(x, bump(&mut x), x)`, the first argument keeps the old value and the
last sees the change. A borrowed argument reserves its variable. Later
arguments may read that variable, including through another call, but may
not change any of it while they evaluate. The borrows take effect together
when the call starts. Only two readers may overlap. Separate fields are
disjoint, and the whole struct overlaps every field. For example, a call can borrow
`&mut line.from.x` and `&mut line.to.x` together. Borrowing `&line.to` alongside
`&mut line.to.x` would overlap.

For an indexed borrow, evaluate its indices once from left to right, then
check bounds before evaluating the next argument. That includes the first
argument of `replace(&mut xs[i], next)`. Later arguments can read `xs`, but
cannot grow, replace or move it. Two borrows through indices of the same
array count as overlapping, even at different indices or into different
fields of those elements. `read(&xs[0], &xs[1])` works with two readers.
`swap(&mut xs[0], &mut xs[1])` is refused. Two arrays in separate fields
of a struct are disjoint.

`print` takes one or more positional arguments
of type `Int`, `Float`, `Bool` or `String`, or of
[an enum that shows its name](#showing-a-case). A single argument may be named `value`.
It evaluates all arguments before writing any of them, separates the values
with one space and ends the line with `\n`. It returns no value.
Integers print in decimal with a leading `-` when negative, booleans print
as `true` or `false`, and strings print their bytes unchanged.

### Evaluation order

Evaluation runs left to right, always:

- Binary operands evaluate left, then right, then the operator applies.
- Call arguments evaluate in the order written, whether positional or named.
  Then the call runs.
- `and` evaluates its right side only when the left is `true`; `or` only when
  the left is `false`; `??` only when the left is `None`.
- An assignment or `let` evaluates its value, then stores it.
- A `while` condition evaluates before every iteration.

## Runtime behavior

A panic prints its message and the source location of the operator or call
that caused it to stderr, then exits with status 101:

```text
panic: integer overflow
  at examples/overflow.sg:2:22
```

The location names the source file containing the failing operation. In a
package this includes the path from the package root. Output printed before
the panic is written to stdout first.

| Panic message | Cause |
| --- | --- |
| `integer overflow` | `+ - *`, unary `-`, `/` or rounding a `Float` produced a result outside `Int` |
| `float overflow` | `+ - *` or `/` produced a result beyond the largest `Float` |
| `square root of a negative number` | `Float#sqrt` of a number below zero |
| `digits out of range` | `String#fixed` was asked for fewer than 0 or more than 100 digits |
| `division by zero` | `/` or `%` with a zero divisor |
| `index out of range` | an array index or byte index was negative or at least the length |
| `key not found` | a read, borrow or update through a map entry required an existing key |
| `slice out of range` | the start was negative, the end was past the byte length or the start exceeded the end |
| `slice splits a character` | either end of a slice fell inside a UTF-8 character |
| `call depth limit exceeded` | a call would make more than 10000 calls active at once, counting `main`, which counts twice if it returns a `Result` |
| `out of stack space` | active calls with large variables would use more memory than there is for calls |
| `out of memory` | an array, map or string exceeded its length or storage limit |
| `cannot read input` | reading the standard input failed |
| `exit status out of range` | `main` returned a number below 0 or above 255 |

Arithmetic and index errors happen at the same point across backends.
The call depth limit agrees unless the stack is smaller than usual.
Memory limits depend on how each backend stores values.

- A native program may use three quarters of the stack it starts with, usually 8 MB. Half
  of that goes first to calls of small functions, whose variables take up to 96 bytes, and
  2.5 MB is enough for 10,000 of those. With a smaller stack, fewer calls may be active.
  Functions with larger variables share the rest, and can call others only if the stack is
  at least 256 KB.
- A JavaScript module uses the engine's own stack. In Node it ends after about 8,000 small
  calls, with `out of stack space`. `node --stack-size=3900` leaves room for 10,000. The
  place it names is the last call that began. An array can hold as many items as elsewhere,
  but there is no limit on memory: when the engine has none left, it may end the program itself. A text
  that is too long for the engine, about 500 million characters in Node, gives `out of memory`.
- The interpreter keeps calls on the heap, and all active calls may take 64 MiB together.
  Live arrays, maps and computed text have a [limit of their own](#how-much-memory-a-script-gets).

A struct, enum, result or option takes at most 4,096 bytes, and the variables, intermediate values and passed
arguments of one function at most 65,536. Tests have no such limit. On 64-bit targets, an `Int` takes 4 bytes, a `Float` 8, a `Bool` 1,
a `String` or `Array<T>` 16 and a `Map<K, V>` 32, excluding their backing storage.
Pass a large struct with `&` to avoid the copy.

A program ends with the status that `main` returns, or 0. See
[starting and ending](#starting-and-ending) for output that cannot be written.

## Implementation

`host/` is a Rust crate with no dependencies, pinned to Rust 1.97.0.

```text
source → lexer → parser → checker + lowering → typed IR → IR validator
                                                            ├── direct generator → machine code (run, embedding)
                                                            ├── interpreter (run, test, embedding)
                                                            ├── C emitter → cc (emit c, build)
                                                            └── JavaScript emitter (emit js)
```

[Rust applications](embedding.md) can interpret scripts or request
[machine code](embedding.md#machine-code) for a trusted entry function.

- The IR uses blocks, `if`, `match`, `loop`, `break`, and `return`. Every
  operand is a variable or a constant, and every operation stores into a
  variable, so evaluation order is fixed in the IR rather than left to C.
- The validator independently rechecks types, variable and string indices,
  `break` placement, and that value-returning functions return on every path. It
  catches some lowering bugs; it is not a soundness proof.
- Generated C passes the number of active calls as a last argument, so the
  [call depth limit](#runtime-behavior) counts across modules without shared
  state.
- The interpreter is the reference lane. Within the stated host resource and
  output limits, the C backend and the direct generator must match its stdout,
  stderr, and exit status.
- With the default `direct` feature on Linux x86-64 and macOS on Apple silicon,
  `sugu run` tries to generate machine code in memory. If it can't, for example
  because a function takes more than 16 parameters, the interpreter runs the program.
  It also runs on other systems and with `--interpret`. A program never restarts
  after execution begins.
- Generated C uses `__builtin_*_overflow` for checked arithmetic and never uses
  program text as a format string. String literals and the source path are
  emitted with octal escapes for every byte outside printable ASCII and for
  `"`, `\`, and `?`.

## Not in this alpha

Explicit `panic`, default arguments, `I64`, `U8`,
barrel modules, inline paths such as `net::http#listen()`, regions, resources,
closures, generics, async, and token, AST, or IR dumps.
Each is rejected with a diagnostic where the lexer or parser can recognize it.
