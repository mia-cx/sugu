# Writing Sugu

```sugu
import std::files
import std::text

struct Crate {
    owner: String
    weight: Int
}

fn parse(source: String) -> Result<Array<Crate>, String> {
    let crates: Array<Crate> = []
    for line in &text#lines(source) {
        let parts = try text#splitOnce(line, ",") else Err("no comma in \(line)")
        let weight = try text#parseInt(parts.after) else e => Err("\(parts.before): \(e)")
        Array#push(&mut crates, Crate(owner: parts.before, weight: weight))
    }
    return Ok(move crates)
}

fn report(crates: &Array<Crate>) -> String {
    let weights: Array<Int> = []
    let totals: Map<String, Int> = Map()
    for crate in &crates {
        Array#push(&mut weights, crate.weight)
        totals[crate.owner] = Map#getOr(&totals, crate.owner, 0) + crate.weight
    }
    let heaviest = try Array#max(&weights) else return "nothing to load"
    let size = "small"
    if heaviest >= 100 {
        size = "large"
    }
    return "\(size) lift, \(Array#sum(&weights)) kg, owners: \(Map#len(&totals))"
}

fn main(args: Array<String>) -> Result<Nothing, String> {
    if Array#len(&args) == 0 {
        return Err("give a file name")
    }
    let path = args[0]
    let source = try files#read(path) else e => Err("\(path): \(e)")
    let crates = try parse(source)
    print(report(&crates))
    return Ok()
}

test "one owner" {
    let crates = try parse("Ada,120\nAda,3")
    expect(report(&crates), "large lift, 123 kg, owners: 1")
}
```

`sugu check main.sg`, `sugu test main.sg`, then `sugu --read . main.sg crates.txt`.

- No semicolons, methods, closures, shadowing, `++` or `let mut`. Every `let` can change.
  A newline ends a statement unless inside `()` or `[]` or after an operator. Write
  `} else {` on one line. Use `::` for paths and types, `#` for calls.
- `if`, `while` and `match` are statements and give no value. Use `and`, `or`, `not`, `break`,
  `continue`. `for i in 0..n` excludes `n`. With `-> T`, `return` on every path.
- `Int` has 32 bits and panics on overflow. No implicit conversions: `Float#fromInt(n)`.
  Interpolation and `print` take text, numbers and booleans. `print(a, b)` puts a space
  between values and ends the line.
- Strings and structs copy. Arrays and maps have one owner: pass them on with `move xs`, or
  lend them with `&xs` to read and `&mut xs` to change, also when passing on a borrow. A type
  that holds one is a `move struct` or `move enum`. Take a part out with `replace(&mut slot, next)`.
- `xs[i]` and `m[key]` panic if nothing is there. `Array#sort(&mut xs)` and
  `Array#sortBy(&mut rows, by: .age, descending: true)` sort in place, as does
  `Map#sortBy(&mut m, by: .value)`. `sortBy` is stable. `for x in &mut xs` changes items.
  `for key, value in &m` follows insertion order until sorted.
- `Array#min(&xs)`, `Array#max(&xs)` and `Map#get(&m, key)` give an `Option`: `Some(x)` or
  `None`. A `Result` is `Ok(x)` or `Err(e)`.
- For both: `try x` returns the failure, `try x else Err("...")` another one, `try x else return y`
  leaves with `y`. In a loop, `else continue` or `else break`. `option ?? 0` has a fallback.
  Or `if let Some(x) = option { ... } else { ... }`, or
  `match result { Ok(x) => ... Err(e) => ... }` with one case per line.
- `sugu interface std::text` lists calls. So do `Array`, `Map`, `String`, `Float` and the other
  modules: files, input, process, json, path, math. `String#len(s)` counts bytes.
  `String#join(&parts, ",")`.
- Read stdin with `let line = try input#line() else break` inside `while true { ... }`.
  `let rows: Array<Row> = try json#decode(source) else e => Err(e.reason)`.
  `try process#run("git", ["status"]) else Err("no git")` gives `.stdout`, `.stderr`, `.status`.
  Check `.status` even on success. `--run` gives that program your full access.
- Permissions come before the file: `--read DIR`, `--write DIR`, `--run NAME`. An `Err` from
  `main` goes to stderr with status 1. `main` can also return the status as `-> Int`.
