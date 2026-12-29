import * as files from "./files.ts";
import { type Loaded, load, loadAll, parse, save } from "./palette_files.ts";

function show(loaded: Loaded): void {
  console.log(String(loaded.missing));
  console.log(loaded.palette.name);
  for (const c of loaded.palette.colors) console.log(c.red * 65536 + c.green * 256 + c.blue);
  console.log(loaded.badLines.length);
  for (const line of loaded.badLines) console.log(line);
}

files.write("dusk", "; dusk\n#392e52\n\nnope\n#FFAA00\n#392E52\n#12345\n");
files.write("empty", "");
show(load("dusk"));
show(load("empty"));
show(load("gone"));
show(parse("#010203\n#zzzzzz"));
const all = loadAll(["dusk", "lost", "empty"], (finished) => console.log(finished));
console.log(all.length);
show(all[1]!);
save(all[0]!.palette, "copy");
show(load("copy"));
