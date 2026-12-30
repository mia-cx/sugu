"""Count code lines and o200k_base tokens in the parsers and the runner."""
from pathlib import Path

import tiktoken

encoding = tiktoken.get_encoding("o200k_base")
for name in ("before.sg", "parse.sg", "src/parse.rs", "src/main.rs"):
    source = (Path(__file__).parent / name).read_text()
    lines = [line for line in source.splitlines() if not line.lstrip().startswith("//")]
    code = "\n".join(lines).strip() + "\n"
    print(name, sum(bool(line.strip()) for line in lines), "lines,", len(encoding.encode(code)), "tokens")
