#!/usr/bin/env python3
"""Drives one editor build through every plugin case in a real terminal
(tmux) and checks what is on screen and on disk.

Usage: drive.py kilo-lua|kilo-sugu|kibi-lua|kibi-sugu
"""
import os, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = os.path.join(HERE, "work")
build = sys.argv[1]
lua = build.endswith("lua")
socket = f"sugu-host-api-{build}"
plugins = os.path.join(WORK, f"plugins-{build}")
prefix = "" if lua else "demo/"
scratch = tempfile.mkdtemp()
document = os.path.join(scratch, "notes.txt")
transcript = []


def tmux(*args):
    return subprocess.run(["/usr/bin/tmux", "-L", socket, "-f", "/dev/null", *args], capture_output=True, text=True).stdout


def start(text):
    with open(document, "w") as file:
        file.write(text)
    tmux("new-session", "-d", "-c", WORK, "-x", "110", "-y", "30", f"./{build} {document}")


def stop():
    tmux("kill-server")
    time.sleep(0.2)


def screen():
    return tmux("capture-pane", "-p").rstrip()


def expect(label, wanted, absent=None, seconds=8):
    end = time.time() + seconds
    while time.time() < end:
        shown = screen()
        if all(w in shown for w in wanted) and not (absent and absent in shown):
            print(f"ok    {label}")
            transcript.append(f"--- {label}\n{shown}\n")
            return
        time.sleep(0.05)
    print(f"FAIL  {label}: wanted {wanted}, not {absent!r}\n{shown}")
    stop()
    sys.exit(1)


def typed(line):
    tmux("send-keys", "C-p")
    tmux("send-keys", "-l", line)
    tmux("send-keys", "Enter")


def helpers():
    """Child processes of the editor."""
    pane = tmux("list-panes", "-F", "#{pane_pid}").strip()
    return subprocess.run(["pgrep", "-P", pane], capture_output=True, text=True).stdout.split()


def check(label, passed):
    print(("ok    " if passed else "FAIL  ") + label)
    if not passed:
        print(screen(), open(document).read(), sep="\n")
        stop()
        sys.exit(1)


enabled = os.path.join(plugins, "enabled.txt")
if os.path.exists(enabled):
    os.unlink(enabled)
trim = f"{prefix}tidy/trim"
start(f"hello big world   \nsecond line  \n# on-save: {trim}\n")
expect("missing plugin: file opens and says why", [f"runs {trim} on save, but it is turned off", "second line"])
check("no helper runs while plugins are off", helpers() == [])
typed("plugins")
expect("list, everything off", [f"{prefix}tidy 1.0.0 by Demo (off)", "Read and change any line in the open file", "Only what it is given"])
tmux("send-keys", "x")
typed(f"plugins enable {prefix}case")
expect("enable a plugin that touches nothing", [f"{prefix}case is on"])
tmux("send-keys", "x")
typed("upper")
expect("run a command", ["HELLO BIG WORLD"])
typed(f"plugins enable {prefix}count")
expect("enable the status plugin", [f"{prefix}count is on"])
tmux("send-keys", "x")
expect("status item", ["words: 3"])
typed(f"plugins enable {prefix}tidy")
expect("asks before granting", ["will be able to:", "Read and change any line", f"enable {prefix}tidy yes"])
tmux("send-keys", "x")
typed(f"plugins enable {prefix}tidy yes")
expect("granted", [f"{prefix}tidy is on"])
tmux("send-keys", "x")
tmux("send-keys", "C-s")
time.sleep(0.5)
check("on-save plugin trimmed every line on disk", open(document).read().rstrip("\n") == f"HELLO BIG WORLD\nsecond line\n# on-save: {trim}")
typed(f"plugins enable {prefix}sneaky")
expect("undeclared access", [f"{prefix}sneaky stays off"] if not lua else [f"{prefix}sneaky is on"])
tmux("send-keys", "x")
if lua:
    typed("sneak")
    expect("undeclared access fails when it runs", ["FileEdit was not granted"], absent="gotcha")
typed(f"plugins enable {prefix}broken yes")
expect("enable the broken plugin", [f"{prefix}broken is on"])
tmux("send-keys", "x")
typed("crash")
expect("failure leaves the file alone", ["zero", "HELLO BIG WORLD"], absent="HALF DONE")
typed("spin")
expect("endless loop stops", ["too long"], absent="HALF DONE")
typed("greedy")
expect("memory limit, then turned off after 3 failures", ["memory", "Turned off", "HELLO BIG WORLD"])
expect("the other plugins still work", ["words: 3"])
typed("plugins")
expect("list, after failures", [f"{prefix}broken 1.0.0 by Demo (stopped:", f"{prefix}case 1.0.0 by Demo (on)"])
tmux("send-keys", "x")
for name in ("case", "count", "tidy", "sneaky"):
    typed(f"plugins disable {prefix}{name}")
    expect(f"disable {name}", [f"{prefix}{name} is off"])
    tmux("send-keys", "x")
expect("status item is gone", ["second line"], absent="words:")
check("helper is gone", helpers() == [])
stop()
start("text\n# on-save: demo/gone/fix\n")
expect("plugin that was never installed", ["runs demo/gone/fix on save, but it is not installed"])
stop()
shutil.rmtree(scratch)
with open(os.path.join(WORK, f"transcript-{build}.txt"), "w") as file:
    file.write("\n".join(transcript))
