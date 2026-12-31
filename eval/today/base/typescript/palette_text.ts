import { type Color, Palette } from "./palette.ts";

/** What `parse` could and could not read. */
export interface Parsed {
  readonly palette: Palette;
  /** Line numbers, from 1, that are not colours. */
  readonly badLines: number[];
}

/** Reads a palette with one `#rrggbb` colour per line. Blank lines and lines starting with `;` are skipped. */
export function parse(content: string, name: string): Parsed {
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

/** Writes a palette in the format `parse` reads. */
export function format(palette: Palette): string {
  return palette.colors.map((c) => `#${hex(c.red)}${hex(c.green)}${hex(c.blue)}\n`).join("");
}

function colorOf(line: string): Color | undefined {
  if (!/^#[0-9a-f]{6}$/i.test(line)) return undefined;
  const pair = (at: number) => Number.parseInt(line.slice(at, at + 2), 16);
  return { red: pair(1), green: pair(3), blue: pair(5) };
}

function hex(value: number): string {
  return value.toString(16).padStart(2, "0");
}
