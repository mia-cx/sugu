/** The text of one field: parts, escapes and folded lines. */

const WIDTH = 30;
/** What a character stands for when it follows a backslash. */
const MEANINGS = new Map([
  ["\\", "\\"],
  [";", ";"],
  ["n", "\n"],
]);

/** Split at the bare semicolons and resolve the escapes. */
export function splitParts(text: string): string[] {
  const parts: string[] = [];
  let part = "";
  for (let position = 0; position < text.length; position++) {
    const char = text[position];
    if (char === ";") {
      parts.push(part);
      part = "";
      continue;
    }
    const meant = char === "\\" ? MEANINGS.get(text[position + 1]) : undefined;
    if (meant !== undefined) position++;
    part += meant ?? char;
  }
  return [...parts, part];
}

export function joinParts(parts: string[]): string {
  return parts.map((part) => part.replace(/[\\;]/g, "\\$&").replaceAll("\n", "\\n")).join(";");
}

/** Break a field into lines. All but the first begin with a space. */
export function fold(text: string): string[] {
  const lines = [text.slice(0, WIDTH)];
  for (let start = WIDTH; start < text.length; start += WIDTH - 1) {
    lines.push(` ${text.slice(start, start + WIDTH - 1)}`);
  }
  return lines;
}
