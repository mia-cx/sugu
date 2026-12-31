import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

/** Embed the Sugu library and local assets so the page opens from disk. */
export function buildPage(url, name, assets = {}) {
    const here = new URL(".", url);
    const library = execFileSync("cargo", [
        "run", "--quiet", "--bin", "sugu", "--", "emit", "js", "--lib", "--host", "view=view.sg", "app"
    ], { cwd: here });
    let page = readFileSync(new URL("index.html", here), "utf8");
    for (const [file, bytes] of Object.entries({ [name + ".mjs"]: library, ...assets })) {
        const type = file.endsWith(".webp") ? "image/webp" : "text/javascript";
        page = page.replace("./" + file, "data:" + type + ";base64," + bytes.toString("base64"));
    }
    const target = new URL("../../target/", here);
    mkdirSync(target, { recursive: true });
    writeFileSync(new URL(name + ".html", target), page);
}
