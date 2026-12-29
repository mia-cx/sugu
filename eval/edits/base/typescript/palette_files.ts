import * as files from "./files.ts";
import { type Color, Palette } from "./palette.ts";

/** What `load` could and could not read. */
export interface Loaded {
  readonly palette: Palette;
  /** Line numbers, from 1, that are not colours. */
  readonly badLines: number[];
}

/** Reads a palette file with one `#rrggbb` colour per line. Blank lines and lines starting with `;` are skipped. */
export function load(name: string): Loaded {
  return parse(files.read(name), name);
}

/** Reads several palette files in order and tells `progress` how many are finished. */
export function loadAll(names: readonly string[], progress: (finished: number) => void): Loaded[] {
  return names.map((name, at) => {
    const loaded = load(name);
    progress(at + 1);
    return loaded;
  });
}

/** Writes a palette in the format `load` reads. Replaces an existing file. */
export function save(palette: Palette, name: string): void {
  files.write(name, palette.colors.map((c) => `#${hex(c.red)}${hex(c.green)}${hex(c.blue)}\n`).join(""));
}

/** The same as `load`, for text that is already in memory. */
export function parse(content: string, name = "Untitled"): Loaded {
  const palette = new Palette(name);
  const badLines: number[] = [];
  content.split(/\r?\n/).forEach((line, at) => {
    if (line === "" || line.startsWith(";")) return;
    const color = colorOf(line);
    if (color) palette.add(color);
    else badLines.push(at + 1);
  });
  return { palette, badLines };
}

function colorOf(line: string): Color | undefined {
  if (!/^#[0-9a-f]{6}$/i.test(line)) return undefined;
  const pair = (at: number) => Number.parseInt(line.slice(at, at + 2), 16);
  return { red: pair(1), green: pair(3), blue: pair(5) };
}

function hex(value: number): string {
  return value.toString(16).padStart(2, "0");
}
