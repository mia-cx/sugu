
Read mixed values one at a time. Here each river reading is 0, 1, 2 or null.
`{"Rhine": [2, null], "Maas": [0, 2]}` becomes `{"byLevel":[["Maas"],[],["Rhine","Maas"]],"missing":1}`.
`json#quote` writes a string as JSON.

```sugu
import std::input
import std::json

move struct Survey {
    byLevel: Array<Array<String>>
    missing: Int
}

fn place(s: &mut Survey, level: Int, river: String) {
    Array#push(&mut s.byLevel[level], river)
}

fn addRiver(s: &mut Survey, river: String, readings: &Array<json::Value>) {
    for reading in readings {
        if let Some(level) = json#int(reading) {
            place(&mut s, level, river)
        } else {
            s.missing += 1
        }
    }
}

fn report(source: String) -> Option<String> {
    let doc = try json#parse(source) else None
    let s = Survey(byLevel: [[], [], []], missing: 0)
    for river in &try json#keys(&doc, doc.root) {
        addRiver(&mut s, river, &try json#arrayField(&doc, doc.root, river))
    }
    let lists: Array<String> = []
    for rivers in &s.byLevel {
        let names: Array<String> = []
        for river in &rivers {
            Array#push(&mut names, json#quote(river))
        }
        Array#push(&mut lists, "[" + String#join(&names, ",") + "]")
    }
    return Some("{\"byLevel\":[" + String#join(&lists, ",") + "],\"missing\":\(s.missing)}")
}

fn main() {
    print(report(input#all()) ?? "bad input")
}
```
