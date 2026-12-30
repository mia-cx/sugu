import { format, parse } from "./palette_text.ts";

const parsed = parse("; short\n#f80\n#FF8800\n#0aB\r\n\n#12\n#1234\n#12345\n#1234567\n#xyz\nf80\n#é1\n#123\n#010203", "Mixed");
for (const color of parsed.palette.colors) console.log(`${color.red} ${color.green} ${color.blue}`);
for (const line of parsed.badLines) console.log(String(line));
console.log(format(parsed.palette));
