# Sugu cookbook

Each example is a complete file. Save it and run `sugu test FILE.sg` to try
its test. See the [guide](for-agents.md) for syntax and the
[alpha reference](alpha.md) for the full rules.

## Count lines from standard input

Save as `count.sg`. Running `printf 'blue\nred\nred\n' | sugu count.sg`
prints `red: 2` then `blue: 1`. The test supplies its own input with `provide`.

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

## Sort scores by a field

Save as `scores.sg`. Running `sugu scores.sg` prints `Bo 5` then `Jo 2`.
The board owns its array. To return the scores, `replace` leaves an empty
array in their place.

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

## Read a JSON file and report errors

Save as `total.sg`. Put `[{"price":4},{"price":3,"quantity":2}]` in `orders.json`.
Running `sugu --read . total.sg orders.json` prints `10`. The test supplies
a map of files, so it needs no permission to read the folder.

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
