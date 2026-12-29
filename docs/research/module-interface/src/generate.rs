//! A synthetic project of about 100 lines per module, and named edits to it.

use std::fmt::Write;
use std::path::Path;

/// Every module imports one of these and two neighbours.
const HUBS: usize = 5;

pub fn project(dir: &Path, modules: usize) {
    let src = dir.join("src/app");
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(&src).unwrap();
    for i in 0..modules {
        std::fs::write(src.join(format!("m{i:03}.sg")), module(i)).unwrap();
    }
}

fn module(i: usize) -> String {
    let mut deps = vec![];
    if i >= HUBS {
        deps.push(i % HUBS);
        for k in [1, 7] {
            // A fixed scramble keeps the import graph irregular and repeatable.
            let back = 1 + (((i * 8 + k) * 2_654_435_761) >> 12) % 40;
            if i >= HUBS + back && !deps.contains(&(i - back)) {
                deps.push(i - back);
            }
        }
    }
    let mut out = String::new();
    for d in &deps {
        let _ = writeln!(out, "import app::m{d:03}");
    }
    let _ = write!(
        out,
        "
/// Settings for stage {i}.
export struct Settings {{
    size: Int
    /// Multiplies every sample.
    gain: Int = 2
    label: String = \"stage {i}\"
}}

/// Samples owned by stage {i}. Move-only, because copies are expensive.
export opaque move struct Buffer {{
    data: Array<Int>
    used: Int
}}

/// Allocates a buffer and fills it.
export fn create(size: Int, fill: Int = 0) -> Buffer {{
    let data: Array<Int> = []
    let at = 0
    while at < size {{
        Array#push(&mut data, step0(fill, at))
        at = at + 1
    }}
    return Buffer(data: data, used: size)
}}

/// Sums the samples, weighted.
export fn measure(buffer: &Buffer, weight: Int = 1) -> Int {{
    let total = 0
    let at = 0
    while at < buffer.used {{
        total = total + buffer.data[at] * weight
        at = at + 1
    }}
    return step1(total, weight)
}}

/// Adds to every sample in place and returns how many changed.
export fn adjust(buffer: &mut Buffer, amount: Int, scale: Int = 2) -> Int {{
    let at = 0
    while at < buffer.used {{
        buffer.data[at] = buffer.data[at] + step2(amount, scale)
        at = at + 1
    }}
    return at
}}

/// Consumes the buffer and returns its first sample.
export fn finish(buffer: Buffer) -> Int {{
    if buffer.used == 0 {{ return 0 }}
    return buffer.data[0]
}}

/// Applies settings to one sample.
export fn blend(settings: &Settings, sample: Int) -> Int {{
    return step2(sample * settings.gain, settings.size)
}}

/// Writes the size of a buffer to the log.
export fn report(buffer: &Buffer) needs {{Log}} {{
    print(measure(&buffer))
}}
"
    );
    for s in 0..3 {
        let next = if s < 2 {
            format!("step{}(total, limit - 1)", s + 1)
        } else {
            "total".into()
        };
        let _ = write!(
            out,
            "
fn step{s}(value: Int, limit: Int) -> Int {{
    // Keep the running total below the limit.
    let total = value + {s}
    if total > limit and limit > 0 {{
        return {next}
    }}
    return total
}}
"
        );
    }
    for (n, d) in deps.iter().enumerate() {
        // Importers use different parts of an interface, so item hashes can tell them apart.
        let call = match (i + n) % 4 {
            0 => format!("m{d:03}#adjust(&mut buffer, amount: size)"),
            1 => format!("m{d:03}#measure(&buffer, weight: 3)"),
            2 => format!("m{d:03}#blend(&m{d:03}::Settings(size: size), 4)"),
            _ => format!("m{d:03}#measure(&buffer) + m{d:03}#finish(m{d:03}#create(size))"),
        };
        let _ = write!(
            out,
            "
fn use{n}(size: Int) -> Int {{
    let buffer = m{d:03}#create(size, fill: {n})
    let result = {call}
    return result + m{d:03}#finish(move buffer)
}}
"
        );
    }
    let uses: String = (0..deps.len())
        .map(|n| format!(" + use{n}(size)"))
        .collect();
    let _ = write!(
        out,
        "
/// Runs the stages that stage {i} builds on.
export fn run(size: Int) -> Int {{
    return size{uses}
}}
"
    );
    out
}

/// Each edit swaps the first text for the second, or back again if it is already applied.
pub const EDITS: [(&str, &str, &str); 9] = [
    (
        "comment",
        "// Keep the running total below the limit.",
        "// Keep it low.\n    // Twice.",
    ),
    (
        "private body",
        "let total = value + 2\n",
        "let total = value + 23\n",
    ),
    (
        "new private function",
        "\nfn step0(",
        "\nfn extra(x: Int) -> Int { return x }\n\nfn step0(",
    ),
    (
        "new exported function",
        "\n/// Sums the samples",
        "\nexport fn added() -> Int { return 1 }\n\n/// Sums the samples",
    ),
    (
        "doc comment",
        "/// Adds to every sample in place",
        "/// Shifts every sample in place",
    ),
    ("default value", "scale: Int = 2)", "scale: Int = 3)"),
    (
        "new parameter with a default",
        "scale: Int = 2) -> Int {",
        "scale: Int = 2, bias: Int = 0) -> Int {",
    ),
    (
        "changed parameter type",
        "amount: Int, scale",
        "amount: Bool, scale",
    ),
    (
        "new permission",
        "scale: Int = 2) -> Int {",
        "scale: Int = 2) -> Int needs {Log} {",
    ),
];

pub fn edit(dir: &Path, module: &str, kind: &str) -> bool {
    let path = dir.join(format!("src/app/{module}.sg"));
    let text = std::fs::read_to_string(&path).unwrap();
    let (_, from, to) = EDITS.iter().find(|e| e.0 == kind).expect("a known edit");
    let next = if text.contains(to) {
        text.replacen(to, from, 1)
    } else {
        text.replacen(from, to, 1)
    };
    std::fs::write(&path, &next).unwrap();
    next != text
}
