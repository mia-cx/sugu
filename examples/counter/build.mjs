// Put the module in the page so it works from disk without a web server.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const here = new URL(".", import.meta.url);
const module = execFileSync("cargo", [
    "run", "--quiet", "--bin", "sugu", "--", "emit", "js", "--lib", "--host", "view=view.sg", "app"
], { cwd: here });
const page = readFileSync(new URL("index.html", here), "utf8");
const target = new URL("../../target/", here);
mkdirSync(target, { recursive: true });
writeFileSync(new URL("counter.html", target),
    page.replace("./counter.mjs", "data:text/javascript;base64," + module.toString("base64")));
