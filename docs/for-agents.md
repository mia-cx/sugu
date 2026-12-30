# Writing Sugu

`cargo install --git https://github.com/mia-cx/sugu sugu` installs the compiler. It
takes Rust 1.97 or newer.
`sugu guide` prints this guide for the installed version.

Each code block is a complete `.sg` file. Run `sugu check app.sg`, `sugu test app.sg`
and `sugu app.sg`. From a source checkout, use `cargo run --` in place of `sugu`. See the
[alpha contract](https://github.com/mia-cx/sugu/blob/main/docs/alpha.md) for exact rules.

## Look up a call

- `sugu interface std::text` prints signatures and docs. Replace `text` with
  `input`, `files`, `path`, `json`, `process` or `math`. `sugu interface std` shows all seven.
- `import std::text` brings in the module. Call `text#split(line, " ")`.
  Use `::` for paths and types, `#` for calls through a module or type, `.` for fields.
  There are no methods.
- `sugu interface Array` lists built-in calls like `Array#len(&xs)`. Try `Map`,
  `String` and `Float` too. These types need no import. Add `--no-docs` after
  `interface` for signatures alone.
- `sugu interface PATH` shows a project's exports. Pass the package directory to
  `check`, `test` and `run` when files import each other. `sugu fmt PATH` formats in place.
  Add `--json` before the path to `check` or `test` for structured diagnostics.

## Read and count

Save as `count.sg`. Running `printf 'blue\nred\nred\n' | sugu count.sg`
prints `red: 2` then `blue: 1`.

```sugu
import std::input
import std::text

fn counts() -> Map<String, Int> {
    let seen: Map<String, Int> = Map()
    while true {
        let line = try input#line() else break
        let key = text#trim(line)
        if key == "" {
            continue
        }
        seen[key] = Map#getOr(&seen, key, 0) + 1
    }
    Map#sortBy(&mut seen, by: .value, descending: true)
    return move seen
}

fn main() {
    for key, n in &counts() {
        print("\(key): \(n)")
    }
}

test "trim before counting and list the most frequent first" {
    provide {Input = "blue\nred\n\n red \n"} {
        let seen = counts()
        expect(Map#keys(&seen), ["red", "blue"])
        expect(seen["red"], 2)
    }
}
```

- End statements with a newline. No semicolons. Continue inside `()` or `[]`,
  or after an operator. Write `} else {` on one line. `//` comments out the rest.
- `let n = 0` declares a mutable local. Assign with `n = 1` or `n += 1`.
  No `let mut`, `++` or shadowing a visible variable. Names use ASCII letters,
  digits and underscores and cannot start with a digit.
- `if`, `while` and `match` are statements. Conditions take `Bool` (`true`, `false`).
  Use `and`, `or`, `not`. `for i in 0..n` excludes `n`. Use `break` and `continue`.
- Functions with `-> T` need an explicit `return` on every path, even after an
  infinite loop. Omit `->` for no value. Arguments can be positional, then named.
  Supply every parameter. No closures or user-defined generics.
- `Int` is signed 32-bit. `/` truncates toward zero on integers. `Float` is finite
  binary64. Overflow and division by zero panic. Types never mix implicitly.
  Use `Float#fromInt(n)`, `Float#round(x)`, `Float#floor(x)` or `Float#ceil(x)`.
- `== !=` compare numbers, strings, booleans and copyable enums without payloads.
  `< <= > >=` compare numbers or strings. Text compares by UTF-8 bytes.
- `String` is copyable. Use `"a" + "b"`, `"total \(n + 1)"` or `String#join(&parts, ", ")`.
  Escapes are `\n`, `\r`, `\t`, `\"` and `\\`. `String#len(s)` counts bytes.
  `String#byteAt(s, i)` reads one. `String#slice(s, start, end)` excludes `end`.
  Both ends must be character boundaries. `String#fromCodePoint(n)` gives an
  `Option<String>`. Use `text#lines` to split lines.
- `print(a, b)` writes one space between values and ends the line. `printError`
  writes to stderr. Both accept the same values as interpolation, namely numbers,
  strings, booleans and copyable enums without payloads.

## Own, borrow and change data

```sugu
struct Score {
    name: String
    points: Int
}

move struct Board {
    scores: Array<Score>
}

fn record(board: &mut Board, name: String, points: Int) {
    Array#push(&mut board.scores, Score(name: name, points: points))
}

fn leaders() -> Array<Score> {
    let board = Board(scores: [])
    record(&mut board, "Jo", points: 2)
    record(&mut board, "Bo", points: 5)
    Array#sortBy(&mut board.scores, by: .points, descending: true)
    return replace(&mut board.scores, [])
}

fn main() {
    for row in &leaders() {
        print(row.name, row.points)
    }
}

test "highest score first" {
    let rows = leaders()
    expect(rows[0], Score(name: "Bo", points: 5))
}
```

Declare one field per line. Construct with every field named. Ordinary structs
copy by value. Arrays and maps always have one owner. A struct or enum holding
one, even indirectly, must say `move struct` or `move enum`.

| Parameter | Argument | What the function receives |
| --- | --- | --- |
| `s: Score` | `s` | An independent copy |
| `b: Board` | `move b` | Ownership. Assign again before reusing `b` |
| `b: &Board` | `&b` | Read access for the call |
| `b: &mut Board` | `&mut b` | Permission to change or replace the caller's value |

- Use a borrowed parameter directly. Repeat `&` or `&mut` when passing it on.
  A borrow cannot be stored or returned. A call may borrow separate fields
  mutably. Two borrows through indices of one array count as overlapping,
  so both must be readers.
- Move a whole variable, including in `return move xs`. A fresh value from a call
  or constructor needs no `move`. Use `replace(&mut slot, next)` to take a field or
  element and leave a new value there.
- `let xs: Array<Int> = []` or `let xs = [3, 1]`. Index from zero. Out of range
  panics. `Array#len(&xs)`, `Array#push(&mut xs, n)`, `Array#remove(&mut xs, i)`
  (returns the element), `Array#copy(&xs)` (copyable elements only).
  `for x in &mut xs` lets you change `x` in place. Never resize during iteration.
- `Array#sort(&mut xs)` sorts numbers or strings. `sortBy` is stable and takes a
  field path. Also available under `Array#` are `reverse`, `sum`, `min`, `max`,
  `contains` and `find`. The last gives an `Option<Int>` index.
- `Map<K, V>` keys are `String` or `Int`. `m[k] = v` inserts or replaces.
  Reading a missing key, even with `+=`, panics. Use `Map#has(&m, k)`,
  `Map#get(&m, k)` (an `Option<V>`) or `Map#getOr(&m, k, fallback)`.
  Both getters copy. `Map#remove(&mut m, k)` takes the value as an `Option<V>`.
  `for k in &m` and `for k, v in &m` read in insertion order until
  `Map#sortBy` reorders entries by `.key` or `.value`. New keys go last.

## Handle missing values and errors

Save as `total.sg`. Run `sugu --read . total.sg orders.json` with a file like
`[{"price":4},{"price":3,"quantity":2}]`. It prints `10`.

```sugu
import std::files
import std::json

struct Order {
    price: Int
    quantity: Option<Int>
}

fn total(path: String) -> Result<Int, String> {
    let source = try files#read(path) else e => Err("\(path): \(e)")
    let rows: Array<Order> = try json#decode(source) else e => Err(e.reason)
    let sum = 0
    for row in &rows {
        let n = 1
        if let Some(q) = row.quantity {
            n = q
        }
        sum += row.price * n
    }
    return Ok(sum)
}

fn main(args: Array<String>) -> Result<Nothing, String> {
    if Array#len(&args) != 1 {
        return Err("give an orders file")
    }
    print(try total(args[0]))
    return Ok()
}

test "missing quantity means one" {
    let data: Map<String, String> = Map()
    data["a"] = "[{\"price\":4},{\"price\":3,\"quantity\":2}]"
    provide {FileRead = &data} {
        expect(total("a"), Ok(10))
        expect(total("b"), Err("b: Missing"))
    }
}
```

- `json#decode` needs a target type. It ignores extra fields. A missing or
  null optional field gives `None`. For unknown shapes, start with `json#parse`.
  Use `json#quote(s)` to write a JSON string including its quotes.
- `Option<T>` holds `Some(value)` or `None`. `Result<T, E>` holds `Ok(value)` or
  `Err(error)`. Give constructors a type through context, as in
  `let r: Result<Int, String> = Ok(1)`. A result cannot be silently discarded.
- `try` unwraps success or returns the failure from this function. The error
  type must match. On an option it propagates `None`. `else Err(...)` or
  `else None` returns that failure immediately. In a loop use `else continue`
  or `else break`. For a fallback value use `if let Some(x) = opt` or `match`.
- `match` takes an option, result or enum. Write one arm per line, such as
  `Ok(n) => print(n)` and `Err(e) => printError(e)`. Cover both cases.
  `Result<Nothing, E>` succeeds with `Ok()` and matches with `Ok =>`.
  Options and results with move-only payloads also have one owner.
  A stored owner needs `try move r` or `match move r`.
  Use `match &r` to read it in place.
- Declare enum cases one per line, with at most one payload each. Construct
  `Token#Word("hi")` or `Token#End`. Match with `Word(s) =>` and `End =>`.
  Only user enums allow a final `else =>` for remaining cases.

## Scripts, packages and tests

- `main` takes no parameters or the arguments after the script as `Array<String>`.
  Return nothing for success or an `Int` exit status (0–255). With
  `Result<Nothing, String>` an error prints to stderr and exits 1. With
  `Result<Int, String>` it exits 2, leaving 1 available for `Ok(1)`.
- Put flags before the script. `--read DIR` and `--write DIR` grant access to
  relative paths under each folder. Use `--no-write` to deny writes during a
  preview. `--run NAME` allows one program. Check its exit status separately
  from whether `process#run` succeeded.
- A package has `main.sg` at its root. `import app::shape as s` loads
  `app/shape.sg`. Use `s#area(p)` and `s::Point`. Imports come first.
  Publish with `export fn`, `export struct` or `export enum`. Document declarations,
  fields and cases with `///`. Single files import only standard modules.
- Exported functions list all services used, even through calls, after the
  result type, e.g. `needs {Input, FileRead}`. The others are `FileWrite` and
  `Programs`. Private functions infer them.
- Tests use `provide` for services. Write `expect(actual, expected)` with the
  expected value spelled out. Each test must reach an `expect`. Test a fallible
  function by comparing its result directly. `sugu test --faults PATH` shows
  changes the tests miss.
