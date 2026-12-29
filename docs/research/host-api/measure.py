#!/usr/bin/env python3
"""Counts code lines, binary sizes and memory for each build in work/.
Memory adds up the editor and its helper, median of five starts. Run after build-kilo.sh and build-kibi.sh."""
import os, re, statistics, subprocess, time

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = os.path.join(HERE, "work")
os.chdir(HERE)


def lines(path, added=False):
    text = open(path).read()
    if added:
        text = "\n".join(l[1:] for l in text.splitlines() if l.startswith("+") and not l.startswith("+++"))
        text = re.sub(r"^\s*(#if.*|#endif|#\[cfg.*)$", "", text, flags=re.M)
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return sum(1 for l in text.splitlines() if l.strip() and not l.strip().startswith("//"))


def tmux(*args):
    return subprocess.run(["/usr/bin/tmux", "-L", "sugu-measure", "-f", "/dev/null", *args], capture_output=True, text=True).stdout


def held(pid):
    """KB: memory only this process holds and cannot drop, and its fair share of everything resident."""
    text = open(f"/proc/{pid}/smaps_rollup").read()
    return [int(re.search(rf"^{name}:\s+(\d+)", text, re.M)[1]) for name in ("Private_Dirty", "Pss")]


def memory(build, on):
    folder = os.path.join(WORK, f"plugins-{build}")
    enabled = os.path.join(folder, "enabled.txt")
    if os.path.isdir(folder):
        with open(enabled, "w") as file:
            file.write(("case \n" if "lua" in build else "demo/case \n") if on else "")
    document = os.path.join(WORK, "measure.txt")
    with open(document, "w") as file:
        file.write("hello\n")
    tmux("new-session", "-d", "-c", WORK, "-x", "100", "-y", "30", f"exec ./{build} {document}")
    time.sleep(0.4)
    if on:
        tmux("send-keys", "C-p"); tmux("send-keys", "-l", "upper"); tmux("send-keys", "Enter")
        time.sleep(0.4)
        assert "HELLO" in tmux("capture-pane", "-p"), build
    pid = tmux("list-panes", "-F", "#{pane_pid}").strip()
    children = subprocess.run(["pgrep", "-P", pid], capture_output=True, text=True).stdout.split()
    result = [sum(column) for column in zip(*map(held, [pid, *children]))]
    tmux("kill-server")
    time.sleep(0.1)
    if os.path.exists(enabled):
        os.unlink(enabled)
    return result


os.sync()  # freshly built files otherwise count as written memory
print("load", os.getloadavg())
print("code lines: minimal.rs", lines("minimal/minimal.rs"), "| minimal_sugu.c", lines("minimal/minimal_sugu.c"), "| minimal_lua.c", lines("minimal/minimal_lua.c"))
for app, shared, ext in (("kilo", "app.h", "c"), ("kibi", "app.rs", "rs")):
    print(f"code lines: {app} hooks {lines(app + '/hooks.patch', True)}, shared {lines(f'{app}/{shared}')},",
          f"sugu {lines(f'{app}/plugins_sugu.{ext}')}, lua {lines(f'{app}/plugins_lua.{ext}')}")
print("code lines: editor.sg", lines("editor.sg"), "| library", {f: lines(f"library/src/{f}") for f in sorted(os.listdir("library/src"))})
for name, path, pattern in (("Lua C API", "kilo/plugins_lua.c", r"\bluaL?_\w+|\bLUA_\w+"), ("Sugu C API", "kilo/plugins_sugu.c", r"\bsugu_\w+")):
    print(f"names used from the {name}:", len(set(re.findall(pattern, open(path).read()))))
for app in ("kilo", "kibi"):
    base = os.path.getsize(f"{WORK}/{app}-original")
    for kind in ("original", "off", "lua", "sugu"):
        size = os.path.getsize(f"{WORK}/{app}-{kind}")
        print(f"size {app}-{kind}: {size} (+{size - base})")
for build in ("kilo-original", "kilo-lua", "kilo-sugu", "kibi-original", "kibi-lua", "kibi-sugu"):
    for on in (False, True):
        if on and "original" in build:
            continue
        runs = [memory(build, on) for _ in range(5)]
        dirty, share = (statistics.median(r[i] for r in runs) for i in (0, 1))
        print(f"KB {build} {'one on' if on else 'off'}: private written {dirty}, proportional {share}  runs {runs}")
