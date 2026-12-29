#!/usr/bin/env python3
"""Writes the same 50,000-line integer program in six languages.

50 modules of 50 functions of 20 lines. Sugu's alpha reads one file, so its
version puts every module in that file. usage: gen.py OUTPUT_DIR [MODULES]"""
import sys
from pathlib import Path

FUNCTIONS = 50

def body(lang, module, index):
    """One 20-line function that calls the one before it."""
    let, end, ty = {
        "sugu": ("let ", "", "Int"), "blood": ("let ", "", "i32"),
        "go": ("", "", "int32"), "rust": ("let mut ", ";", "i32"),
        "zig": ("var ", ";", "i32"), "c": ("int32_t ", ";", "int32_t"),
    }[lang]
    bare = lang in ("sugu", "blood", "go", "rust")
    test = (lambda c: c) if bare else (lambda c: f"({c})")
    both = " and " if lang in ("sugu", "zig") else " && "
    init = (lambda n, v: f"{n} := {v}") if lang == "go" else \
           (lambda n, v: f"var {n}: i32 = {v};") if lang == "zig" else \
           (lambda n, v: f"{let}{n} = {v}{end}")
    const = (lambda n, v: f"const {n} = {v};") if lang == "zig" else \
            (lambda n, v: f"let {n} = {v};") if lang == "rust" else init
    rem = (lambda a, b: f"@rem({a}, {b})") if lang == "zig" else (lambda a, b: f"{a} % {b}")
    loop = "for" if lang == "go" else "while"
    name = {"sugu": f"m{module}_f{index}", "c": f"m{module}_f{index}", "go": f"F{index}"}.get(lang, f"step{index}")
    head = {
        "sugu": f"fn {name}(a: Int, b: Int) -> Int {{", "blood": f"pub fn {name}(a: i32, b: i32) -> i32 {{",
        "go": f"func {name}(a, b int32) int32 {{", "rust": f"pub fn {name}(a: i32, b: i32) -> i32 {{",
        "zig": f"pub fn {name}(a: i32, b: i32) i32 {{", "c": f"int32_t {name}(int32_t a, int32_t b) {{",
    }[lang]
    if index:
        prev = f"m{module}_f{index-1}" if lang in ("sugu", "c") else \
               f"gen.m{module}.step{index-1}" if lang == "blood" else f"F{index-1}" if lang == "go" else f"step{index-1}"
    elif module:
        prev = {"sugu": f"m{module-1}_f0", "c": f"m{module-1}_f0", "go": f"m{module-1}.F0",
                "rust": f"crate::m{module-1}::step0", "zig": f"m{module-1}.step0", "blood": f"gen.m{module-1}.step0"}[lang]
    else:
        prev = None
    call = f"{prev}({rem('total', 100)}, {rem('b', 10)}) + 1" if prev else "total - 1"
    return "\n".join([
        head,
        f"    {init('total', rem('a', 97) + ' + 7')}",
        f"    {init('i', 'int32(0)' if lang == 'go' else '0')}",
        f"    {loop} {test('i < ' + rem('b', 5) + ' + 3')} {{",
        f"        {const('mixed', 'total * 31 + i * 3')}",
        f"        if {test(rem('mixed', 3) + ' == 0')} {{",
        f"            total = {rem('mixed', 1009)} + 1{end}",
        f"        }} else if {test(rem('mixed', 5) + ' < 2')} {{",
        f"            total = {rem('mixed', 2003)} - i{end}",
        "        } else {",
        f"            total = total + {rem('mixed', 17)}{end}",
        "        }",
        f"        i = i + 1{end}",
        "    }",
        f"    if {test('total > 1000' + both + 'a < b')} {{",
        f"        return {call}{end}",
        "    }",
        f"    return total{end}",
        "}", "", ""])

def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)

def main():
    out, modules = Path(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 50
    code = lambda lang, m: "".join(body(lang, m, i) for i in range(FUNCTIONS))
    last = FUNCTIONS - 1
    sugu = "".join(code("sugu", m) for m in range(modules))
    calls = "".join(f"    sum = sum + m{m}_f{last}({m}, 1000)\n" for m in range(modules))
    write(out / "sugu/main.sg", sugu + "fn main() {\n    let sum = 0\n" + calls + "    print(sum)\n}\n")
    for m in range(modules):
        prev = m - 1
        use = f'import "gen/m{prev}"\n\n' if m else ""
        write(out / f"go/m{m}/m.go", f"package m{m}\n\n" + use + code("go", m))
        write(out / f"rust/src/m{m}.rs", code("rust", m))
        write(out / f"zig/m{m}.zig", (f'const m{prev} = @import("m{prev}.zig");\n\n' if m else "") + code("zig", m))
        write(out / f"blood/m{m}.blood", f"namespace gen.m{m}\n\n" + code("blood", m))
        protos = f"int32_t m{prev}_f0(int32_t a, int32_t b);\n" if m else ""
        write(out / f"c/m{m}.c", "#include <stdint.h>\n" + protos + code("c", m))
    each = lambda f: "".join(f(m) for m in range(modules))
    write(out / "go/go.mod", "module gen\n\ngo 1.26\n")
    write(out / "go/main.go", 'package main\n\nimport (\n\t"fmt"\n' + each(lambda m: f'\t"gen/m{m}"\n') +
          ")\n\nfunc main() {\n\tvar sum int32\n" + each(lambda m: f"\tsum += m{m}.F{last}({m}, 1000)\n") + "\tfmt.Println(sum)\n}\n")
    write(out / "rust/Cargo.toml", '[package]\nname = "gen"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n')
    write(out / "rust/src/main.rs", each(lambda m: f"mod m{m};\n") + "fn main() {\n    let mut sum = 0i32;\n" +
          each(lambda m: f"    sum += m{m}::step{last}({m}, 1000);\n") + '    println!("{sum}");\n}\n')
    write(out / "zig/main.zig", 'const std = @import("std");\npub fn main() void {\n    var sum: i32 = 0;\n' +
          each(lambda m: f'    sum += @import("m{m}.zig").step{last}({m}, 1000);\n') + '    std.debug.print("{d}\\n", .{sum});\n}\n')
    write(out / "blood/package.blood", 'Package {\n    name: "gen"\n    version: "0.1.0"\n    entry: "gen.main"\n}\n')
    write(out / "blood/main.blood", "namespace gen.main\n\npub fn main() needs { std.sys.Stdio } fails { std.sys.IoError } {\n    let sum = 0\n" +
          each(lambda m: f"    sum = sum + gen.m{m}.step{last}({m}, 1000)\n") + '    std.sys.Stdio.write_out("$sum\\n")?\n}\n')
    write(out / "c/main.c", "#include <stdint.h>\n#include <stdio.h>\n" + each(lambda m: f"int32_t m{m}_f{last}(int32_t a, int32_t b);\n") +
          "int main(void) {\n    int32_t sum = 0;\n" + each(lambda m: f"    sum += m{m}_f{last}({m}, 1000);\n") + '    printf("%d\\n", sum);\n}\n')

main()
