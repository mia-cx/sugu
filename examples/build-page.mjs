import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

/** Embed the Sugu library and any local modules so the page opens from disk. */
export function buildPage(url, name, ...modules) {
    const here = new URL(".", url);
    const library = execFileSync("cargo", [
        "run", "--quiet", "--bin", "sugu", "--", "emit", "js", "--lib", "--host", "view=view.sg", "app"
    ], { cwd: here });
    let page = readFileSync(new URL("index.html", here), "utf8");
    function embed(file, bytes) {
        page = page.replace("./" + file, "data:text/javascript;base64," + bytes.toString("base64"));
    }
    embed(name + ".mjs", library);
    for (const file of modules) embed(file, readFileSync(new URL(file, here)));
    const target = new URL("../../target/", here);
    mkdirSync(target, { recursive: true });
    writeFileSync(new URL(name + ".html", target), page);
}
