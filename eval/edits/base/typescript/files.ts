const files = new Map<string, string>();

/** Reads a whole text file. A missing file reads as empty text. */
export function read(name: string): string {
  return files.get(name) ?? "";
}

/** Creates or replaces a text file. */
export function write(name: string, text: string): void {
  files.set(name, text);
}
