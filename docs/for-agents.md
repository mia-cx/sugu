# Writing Sugu

Save this example as `main.sg`. Run `sugu check main.sg`, `sugu test main.sg`, then `sugu main.sg`.
In `main.sg`, `import cards` loads `cards.sg` beside it, and `cards#deal()` calls its `export fn deal()`.
A subfolder with its own `main.sg` is another program.

```sugu
fn halfPrice(prices: &Array<Int>) -> Array<Int> {
    let sale: Array<Int> = []
    for price in prices {
        Array#push(&mut sale, price / 2)
    }
    return move sale
}

fn main() {
    let prices = [10, 6]
    let sale = halfPrice(&prices)
    match Array#min(&sale) {
        Some(price) => print("From $\(price)")
        None => print("Sold out")
    }
}

test "round down" {
    expect(halfPrice(&[9, 5]), [4, 2])
}
```

- End statements with a newline. No semicolons. Continue inside `()`, `[]` or
  after an operator. Write `} else {` on one line. Comments start with `//`.
- `let n = 0` is mutable. Use `n = 1` or `n += 1`. No `let mut`, `++` or shadowing.
- `if`, `while` and `match` are statements. Conditions take `Bool` (`true`, `false`).
  Use `and`, `or`, `not`. `for i in 0..n` excludes `n`. Loops take `break` and `continue`.
- With `-> T`, write `return` on every path, even after an infinite loop.
  Omit `->` for no value. Positional arguments precede named ones. No methods or closures.
- `Int` is signed 32-bit. Integer division truncates toward zero. `Float` is finite
  binary64. Overflow and division by zero panic. No implicit conversions. Use `Float#fromInt(n)`.
- Compare numbers or strings (UTF-8 bytes) with `== != < <= > >=`. Equality, printing and
  interpolation also accept booleans and copyable enums without payloads.
  `print(a, b)` writes a space between values and a final newline. `printError` uses stderr.

## Data

- Declare one field per line in `struct Row { ... }`. Name every field in
  `Row(name: "Ada", age: 30)`. Read or assign `row.age`. Strings and ordinary structs copy.
- Arrays and maps have one owner. Declare structs or enums holding one
  with `move struct` or `move enum`.
  Move whole variables with `move xs` or `return move xs`. Reassign before
  reuse. Fresh values need no `move`. Take a field or element with `replace(&mut slot, next)`.
- `x: &T` lets a function read `x`. `x: &mut T` also lets it change `x`. Lend with `&x`.
  A borrowed name can go straight to a reader without another `&`. This includes
  both kinds of parameter, array items and map values in loops, and payloads from
  `match &v` or `if let Some(x) = &v`.
  Inside `for row in &rows`, write `Array#len(row)` or `for n in row`.
  Always write `&mut` for changes, as in `Array#push(&mut xs, 1)`.
  Borrows can't be stored or returned. A mutable borrow is exclusive.
- Array indices start at zero. `xs[i]` panics outside `0..Array#len(&xs)`.
  `Array#insert(&mut xs, i, x)` accepts 0 through len. `Array#remove(&mut xs, i)` returns the item. `Array#append(&mut xs, &more)` and `Array#copy(&xs)` need copyable items.
  `for x in &xs` reads, `for x in &mut xs` lets you change each item. Never resize while iterating.
- `Array#sum(&xs)` returns a number. `Array#min(&xs)` and `Array#max(&xs)` return
  `Option<T>`, `Array#find(&xs, x)` an `Option<Int>` index. `Array#sort(&mut xs)`
  and `Array#sortBy(&mut rows, by: .age, descending: true)` sort in place.
  `sortBy` is stable.
- `let m: Map<String, Int> = Map()`. Keys are `String` or `Int`. Reading a missing
  key panics. Use `m[k] = Map#getOr(&m, k, 0) + 1`. `Map#get(&m, k)` returns
  `Option<V>`. `for k, v in &m` follows insertion order until `Map#sortBy(&mut m, by: .value)`.

## Errors

- `Option<T>` is `Some(value)` or `None`. `Result<T, E>` is `Ok(value)` or `Err(error)`.
  Give constructors a type, e.g. `let at: Option<Int> = None`. Never discard a result.
- `try f()` unwraps success or returns `None` or `Err` from this function.
  Error types must match. In a test, `Err` or `None` at `try` fails the test.
  Reach `expect(actual, expected)` in each test. Write out the expected value.
- Change the failure with `let s = try files#read(path) else e => Err("\(path): \(e)")`,
  `else Err("missing")` or `else None`. In loops use `else continue` or `else break`.
- `opt ?? 0` replaces `None`. `try opt else return x` leaves with `x`. Otherwise use
  `if let Some(x) = opt { ... }` or cover both cases in `match`.
  For `Result<Nothing, E>`, write `return Ok()` and match with `Ok =>` and `Err(e) =>`.
  For move-only payloads use `try move r`, `match move r` or read with `match &r`.

## Scripts

- `fn main(args: Array<String>) -> Result<Nothing, String>` gets arguments after
  the file. `Err(message)` prints to stderr and exits 1. A `main` with `-> Int` chooses the status.
- Before the file, `--read DIR` and `--write DIR` allow relative paths under each folder.
  `--run NAME` allows a program with your full access. `--memory MIB` limits the heap.
- `sugu interface std::text` shows signatures and docs. Try `std`, a package path
  or a built-in type (`Array`, `Map`, `String`, `Float`). Built-ins need no import.
- Put imports first, e.g. `import std::text`. Use `::` for paths and types, `#` for
  calls. Import each module you use (text, files, input, process, json, path, math).
- Join with `a + b` or `String#join(&parts, ",")`. `String#len(s)` counts bytes.
  `text#trim(s)` returns text, `text#split(s, ",")` an array.
  Loop over a call with `&` too, as in `for line in &text#lines(s) { ... }`.
- `input#all()` reads the rest of stdin as a string, keeping line endings. For one line
  at a time, put `let line = try input#line() else break` inside `while true { ... }`.
- `let out = try process#run("git", ["status"]) else Err("failed")` gives
  `.stdout`, `.stderr` and `.status`. Check the status even on success.
- Give JSON a target type, e.g. `let rows: Array<Row> = try json#decode(s) else e => Err(e.reason)`.
  A struct reads an object by its keys, or a list such as `["Ada", 30]` by the order of its fields.

[Cookbook](https://github.com/mia-cx/sugu/blob/main/docs/cookbook.md) ·
[Full reference](https://github.com/mia-cx/sugu/blob/main/docs/alpha.md)
