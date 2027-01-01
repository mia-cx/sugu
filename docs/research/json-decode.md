# Reading JSON into a declared type

Design and measurements by GPT-6.3 Astra and Claude Opus 5.6.

A script that knows its input shape can declare it once. If a field is missing or has the
wrong type, the error names the path to it, even inside a list.

```sugu
import std::json

struct Label {
    name: String
}

move struct Issue {
    number: Int
    title: String
    labels: Array<Label>
}

fn titles(text: String) -> Result<Nothing, String> {
    let issues: Array<Issue> = try json#decode(text) else e => Err(e.reason)
    for issue in &issues {
        print(issue.title)
    }
    return Ok()
}
```

For `[{"number":7,"title":"Bug","labels":[{"name":null}]}]` the error reads
`$[0].labels[0].name: expected String, got null`.

## At the call

`json#decode` takes one `String` and returns `Result<T, json::Error>`.
The caller supplies the target through the expected type, just as a caller supplies the type
of `[]`. The usual module and alias rules apply.

- `let r: Result<Issue, json::Error> = json#decode(text)` gives the result itself.
- `let issue: Issue = try json#decode(text)` supplies the success type through `try`.
  Adding `else` can change how the caller handles the error and leaves that type alone.
- `return json#decode(text)` works in a function returning `Result<Issue, json::Error>`.
- `show(try json#decode(text))` uses the declared parameter type of `show` for an owned
  argument, including a move-only one.
- `let issue = try json#decode(text)` has no target type. The compiler points to the call
  and suggests a typed declaration, such as `let issue: Issue = try json#decode(text)`.
  It gives the same advice for `json#decode<Array<Issue>>(text)`. It never guesses from
  later uses or the input text.

A target must be legal under the existing type, size, ownership and visibility rules,
including the enclosing `Result`. A private struct works in its own module. A caller in
another module can use an exported struct. Decoding gives an owned value. A field that
owns an array or a map still requires a `move struct`.

## Which values fit

| Target | Accepted JSON |
| --- | --- |
| `String` | A string, with escapes decoded |
| `Bool` | `true` or `false` |
| `Int` | A number spelled without a fraction or exponent from −2,147,483,648 through 2,147,483,647 |
| `Float` | Any number that rounds to a finite Sugu `Float`, with the same rounding and zero as `json#float` |
| `Array<T>` | An array, decoding every element as `T` in order |
| `Map<String, T>` | An object, decoding every value as `T` and keeping keys in order of first appearance |
| A struct | An object, decoding the fields by their exact, case-sensitive names and ignoring extra keys, or [a list with the fields in order](#a-list-for-a-struct) |
| `Option<T>` | `None` for `null` or an absent struct field. Otherwise `Some` of the value decoded as `T` |

For `Int`, `-0` gives 0, as with `json#int`. A GitHub issue can have `"body": null`, so
declare its field as `body: Option<String>`.

These rules compose. A wrong kind inside an option is an error. For `Option<Option<Int>>`,
`null` gives the outer `None` and `7` gives `Some(Some(7))`. In a map, a present key with a
`null` value still has an entry when its value type is optional.

### A list for a struct

Some formats send a row as a list, such as `["bay","gull",1,4]`. Every struct takes either
shape, also inside another one. The first item is the first declared field, and so on.

- Items can only be left out at the end, and only for options. In the middle, an option
  needs an explicit `null`, so that the later items keep their place.
- More items than fields are an error. Otherwise a forgotten field in the middle could
  shift the rest without anyone noticing.
- Swapping two fields of the same type changes what a row means. An object doesn't care.

Where the type of an item depends on another one, as in `["add", 1]` and `["rename", "x"]`,
use `json#parse`.

Every other target fails at compile time, including an enum, a `Result` inside the target
and a map with integer keys. The diagnostic at the call names the unsupported type and
where it occurs, such as `Issue.labels[].color` for an enum field of a label. This applies
even if a particular input would leave a list empty or a field absent.

## Which error wins

Read one complete JSON value using the same syntax, whitespace and depth rules as
`json#parse`. Count open arrays and objects, including those in skipped content. The
128th is allowed and the 129th fails. A syntax error anywhere gives exactly the `at` and
`reason` of `parse`, even when an earlier value has the wrong type.

Compare keys after decoding their escapes. The last occurrence wins, keeping the key's
first position. With an `Int` field `n`, `{"n":false,"\u006e":2}` gives 2. A syntax error
in the replaced value still fails.

After applying those rules, check the outer kind first, then descend one child at a time.
For a list that stands for a struct, its length counts as part of the kind.
Visit struct fields in declaration order, array elements by increasing index and map
entries in first-key order. Report the first failure in that traversal. A missing required
field fails when its turn comes. A failure returns no partial value.

## Finding a bad field

Use the existing `json::Error`. Its `at` is a zero-based UTF-8 byte offset into the original
source. Point at the first byte of the offending value after whitespace, or at the closing
`}` or `]` around a missing field. For a repeated key use its final value. If a list has
more items than its struct has fields, point at the first one too many.

A shape error has the reason `PATH: expected EXPECTED, got ACTUAL`.

- Start at `$`. Append `.field` for a struct, `[0]` for the first array element and
  `["key"]` for a map entry, quoting the decoded key with `json#quote`.
- Use `String`, `Bool`, `Int` or `Float` for a scalar expectation, `array` for an array,
  `object` for a map and `object or array` for a struct. For a present, non-null option use its inner expectation.
- Use `string`, `boolean`, `number`, `null`, `array`, `object` or `missing` for the actual kind.
- For an `Int`, first reject a decimal point or exponent with
  `got number with a fraction or exponent`. For a `Float` that would overflow, use
  `got number out of range`. For an integer outside the range, say what holds it as well:
  `got number out of range. A Float is exact up to 2^53, and json#number keeps the text`.

| Target | Input | at | reason |
| --- | --- | ---: | --- |
| `Int` | `  1e3` | 2 | `$: expected Int, got number with a fraction or exponent` |
| `Label` | `{"x":"é"}` | 9 | `$.name: expected String, got missing` |
| `Array<Label>` | `[{"name":7}]` | 9 | `$[0].name: expected String, got number` |
| `Array<Label>` | `[[7]]` | 2 | `$[0].name: expected String, got number` |
| `Array<Label>` | `[["a",  7]]` | 8 | `$[0]: expected 1 items, got more` |
| `Map<String, Bool>` | `{"a.b":true,"a.b":0}` | 18 | `$["a.b"]: expected Bool, got number` |

Scripts that need only some fields, or deliberately skip values of the wrong kind,
can keep using `json#parse` and the existing field readers.

## Two prototypes

The direct reader took about half the time of a script that extracts the fields by hand.
It also used less memory. The other reader kept a parsed document with byte offsets
and converted its values to the declared type. It took more time than the script.

| Reader | Required fields | With extra fields | Peak memory with extras | Program size |
| --- | ---: | ---: | ---: | ---: |
| `json#parse` with hand-written field reads | 7.09 ms | 13.74 ms | 14,492 KiB | 101,512 bytes |
| Document with offsets, then conversion | 8.49 ms | 17.83 ms | 15,330 KiB | 104,952 bytes |
| Directly from the text | 3.40 ms | 5.99 ms | 3,748 KiB | 109,016 bytes |

These are separate Sugu programs built from the same compiler at `53240ba` with GCC 14.2 on
Linux amd64. Each decoded 4,000 issues with a number, title, creation date, state and two
labels, and used every decoded field in a checksum. The two synthetic files were 526,802
and 1,054,802 bytes. The larger one added a body, a reporter, a closing date and a list of
assignees that the target type ignores. Each process read one file and decoded it three
times. Times are medians per decode across 12 processes per reader and file after a warmup,
rotating the run order. Memory is the median peak resident size of the process.

The direct reader keeps the latest value or shape error for each declared field. At the end
of the object it uses those results in declaration order. A syntax error stops the reader at
once, even inside a value it was skipping. This avoids a map for each struct and lets a later
key replace a bad value. It still has to read every byte of a valid document.

An independent Python model checked 164 generated types on 19,844 inputs starting at seed
873950. The generated readers agreed on 12,068 matches, 3,876 shape errors and 3,900 syntax
errors. Each program ran in the interpreter and the development backend, and a sample also
ran as release builds. The checker compared each syntax error with `json#parse`.

The prototype generated Sugu source outside the compiler. These measurements do not cover
compiler integration, type inference or diagnostics. The release compiler at that revision
was 2,031,688 bytes on the same machine, leaving 65,464 bytes under the 2 MiB limit.
