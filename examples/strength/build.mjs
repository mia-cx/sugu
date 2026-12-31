import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { buildPage } from "../build-page.mjs";

const read = file => readFileSync(new URL(file, import.meta.url));
// A single-file plugin cannot export functions. Give it a package and a public entry.
const dir = new URL("../../target/strength-preview/", import.meta.url);
mkdirSync(dir, { recursive: true });
const main = Buffer.concat([read("preview.sg"), Buffer.from("\n"), read("../photo/bayer.sg")]);
writeFileSync(new URL("main.sg", dir), main);
writeFileSync(new URL("palette.sg", dir), read("palette.sg"));
const preview = execFileSync("cargo", [
    "run", "--quiet", "--bin", "sugu", "--", "emit", "js", "--lib", fileURLToPath(dir)
], { cwd: new URL(".", import.meta.url) });

buildPage(import.meta.url, "strength", {
    "dom.mjs": read("dom.mjs"),
    "picture.mjs": read("picture.mjs"),
    "preview.mjs": preview,
    "lake.webp": read("../../apps/web/public/lake-1440.webp"),
});
