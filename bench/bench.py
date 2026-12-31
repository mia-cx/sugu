#!/usr/bin/env python3
"""Measures Sugu and Blood against the limits in DIRECTION.md, and prints a table.

usage: python3 bench/bench.py [--sugu]

--sugu leaves out Blood, which takes most of the time.

Linux amd64 only. The first run downloads a pinned Blood into ~/.cache/sugu-bench
(see tools.sh). The large program comes from docs/research/codegen/gen.py: 50,000
lines of integer code in 50 modules, and a small one that calls them. Run it on a quiet machine; it says how busy
the machine was. It takes about a minute and a half."""
import argparse, os, re, shutil, statistics, subprocess, sys, tempfile, time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
RESEARCH = REPO / "docs/research"
PROGRAMS = REPO / "bench/programs"
SUGU = REPO / "target/release/sugu"
TOOLS = Path.home() / ".cache/sugu-bench"
CLANG_LIBRARIES = f"{TOOLS}/clang/usr/lib/x86_64-linux-gnu"
KB, MB = 1024, 1024 * 1024

# Name, Sugu source, and the answer, worked out without either compiler.
SPEED = [
    ("Function calls", RESEARCH / "codegen/calls.sg", "2178309"),
    ("Error diffusion", RESEARCH / "mobile-plugins/diffuse.sg", "2129920"),
    ("Prime counting", PROGRAMS / "primes.sg", "17984"),
]
PACKAGE = 'Package {\n    name: "gen"\n    version: "0.1.0"\n    entry: "gen.main"\n}\n'
TESTS, TESTS_PER_FILE = 1000, 50


def run(command, cwd, env=None, compare_with=None):
    """Runs one command. Returns seconds and the peak bytes of its largest process."""
    with tempfile.TemporaryFile() as log:
        # A direct build also runs the program. Keep stdout for comparison
        # after timing and let any compiler errors go straight to the terminal.
        stdout, stderr = (log, None) if compare_with else (subprocess.DEVNULL, log)
        start = time.perf_counter()
        child = subprocess.Popen(command, cwd=cwd, env=env, stdout=stdout, stderr=stderr)
        _, status, usage = os.wait4(child.pid, 0)
        seconds = time.perf_counter() - start
        child.returncode = os.waitstatus_to_exitcode(status)
        if child.returncode:
            log.seek(0)
            sys.exit(f"{command} failed:\n{log.read().decode()[-800:]}")
        if compare_with:
            log.seek(0)
            actual = log.read()
            expected = subprocess.check_output([compare_with])
            if actual != expected:
                sys.exit(f"{command} printed {actual!r}, release build printed {expected!r}")
    return seconds, usage.ru_maxrss * KB


def repeat(command, cwd, env=None, before=lambda: None, runs=5, enough=6, compare_with=None):
    """Median seconds and peak bytes. Stops after `enough` seconds, once it has two runs."""
    samples = []
    while len(samples) < runs and (len(samples) < 2 or sum(s for s, _ in samples) < enough):
        before()
        samples.append(run(command, cwd, env, compare_with))
    return statistics.median(s for s, _ in samples), max(m for _, m in samples)


def answer(program):
    return subprocess.run([program], capture_output=True, text=True, check=True).stdout.strip()


class Edits:
    """Changes one constant in one function in the middle of the large program.

    Each module's last function is the one `main` calls, so this changes the
    answer. Without that, a stale executable would look correct."""

    def __init__(self, path, function):
        self.path, self.function, self.constant = path, function, 7

    def __call__(self):
        self.constant += 1
        text = self.path.read_text()
        at = text.index(self.function)
        self.path.write_text(text[:at] + re.sub(r"\+ \d+\n", f"+ {self.constant}\n", text[at:], count=1))

    def finish(self):
        """Leaves the same program for both languages, so their answers can be compared."""
        self.constant = 999
        self()


def measure_sugu(work):
    compiler, libraries = release_compiler()
    cache = work / "sugu-cache"
    env = dict(os.environ, CC=compiler, XDG_CACHE_HOME=str(cache)) | libraries
    forget = lambda: shutil.rmtree(cache, ignore_errors=True)
    big, output = work / "big/sugu", work / "sugu.out"
    edit = Edits(big / "m25.sg", "fn step49(")
    check = [SUGU, "check", "."]
    build = lambda source, to: [SUGU, "build", source, "-o", to]
    got = {"release compiler": Path(compiler).name}
    got["check"], check_memory = repeat(check, big, env, before=forget)
    _, emit_memory = repeat([SUGU, "emit", "c", "."], big)
    got["release"], got["release memory"] = repeat(build(".", output), big, env, before=forget)
    got["answer"] = answer(output)
    got["release again"], _ = repeat(build(".", output), big, env)
    direct = [SUGU, "direct", "."]
    dev_env = env.copy()

    def cold_direct():
        # Leave the release objects alone. The edits reuse the last cold run's cache.
        dev_env["XDG_CACHE_HOME"] = tempfile.mkdtemp(dir=work)

    def edit_direct():
        edit()
        run(build(".", output), big, env)

    got["dev"], dev_memory = repeat(direct, big, dev_env, before=cold_direct, compare_with=output)
    got["dev edit"], edit_memory = repeat(direct, big, dev_env, before=edit_direct, compare_with=output)
    got["memory"] = max(check_memory, emit_memory, dev_memory, edit_memory)
    run(check, big, env)
    got["check again"], _ = repeat(check, big, env)
    got["check edit"], _ = repeat(check, big, env, before=edit)
    got["release edit"], _ = repeat(build(".", output), big, env, before=edit)
    edit.finish()
    run(build(".", output), big, env)
    got["edited answer"] = answer(output)
    got["compiler"] = SUGU.stat().st_size

    hello = work / "hello.out"
    run(build(REPO / "examples/hello.sg", hello), work, env)
    got |= footprint(work, hello)
    for name, source, expected in SPEED:
        run(build(source, speed_program(work, "sugu", name)), work, env)

    package = work / "sugu-tests"
    package.mkdir()
    for file in range(TESTS // TESTS_PER_FILE):
        text = "export fn double(n: Int) -> Int {\n    return n * 2 + 0\n}\n"
        text += "fn main() {}\n" if file == 0 else ""
        for test in range(TESTS_PER_FILE):
            text += f'\ntest "doubles {test}" {{\n    expect(double({test}), {test * 2})\n}}\n'
        (package / f"{'main' if file == 0 else f't{file}'}.sg").write_text(text)
    target, zeros = package / "t7.sg", iter(range(1, 100))
    original = target.read_text()

    def edit_test():
        n = next(zeros)
        target.write_text(original.replace("+ 0", f"+ {n} - {n}"))

    got["tests"], _ = repeat([SUGU, "test", "."], package, env, before=forget)
    got["tests edit"], _ = repeat([SUGU, "test", "."], package, env, before=edit_test)
    return got


def measure_blood(work):
    path = os.pathsep.join(map(str, [blood_directory(), TOOLS / "clang/bin", os.environ["PATH"]]))
    cache = work / "cache"
    env = dict(os.environ, PATH=path, LD_LIBRARY_PATH=CLANG_LIBRARIES, XDG_CACHE_HOME=str(cache))
    blood = str(blood_directory() / "blood")
    forget = lambda: shutil.rmtree(cache / "blood", ignore_errors=True)
    big, output = work / "big/blood", work / "blood.out"
    edit = Edits(big / "m25.blood", "fn step49(")
    build = lambda kind: [blood, "build", kind, "gen.main.main", "-o", output]
    got = {}
    got["check"], _ = repeat([blood, "check"], big, env, before=forget)
    got["dev"], got["memory"] = repeat(build("--dev"), big, env, before=forget)
    got["release"], got["release memory"] = repeat(build("--release"), big, env, before=forget)
    got["answer"] = answer(output)
    # Fill Blood's cache for each command, so an edit is measured against it.
    run([blood, "check"], big, env)
    got["check edit"], _ = repeat([blood, "check"], big, env, before=edit)
    run(build("--dev"), big, env)
    got["dev edit"], _ = repeat(build("--dev"), big, env, before=edit)
    run(build("--release"), big, env)
    got["release edit"], _ = repeat(build("--release"), big, env, before=edit)
    edit.finish()
    run(build("--release"), big, env)
    got["edited answer"] = answer(output)
    got["compiler"] = Path(blood).stat().st_size

    def compile_program(name):
        package = work / f"blood-{name}"
        package.mkdir()
        (package / "package.blood").write_text(PACKAGE)
        shutil.copy(PROGRAMS / f"{name}.blood", package / "main.blood")
        run(build("--release"), package, env)

    compile_program("hello")
    got |= footprint(work, output)
    for name, source, expected in SPEED:
        compile_program(source.stem)
        shutil.copy(output, speed_program(work, "blood", name))

    package = work / "blood-tests"
    package.mkdir()
    (package / "package.blood").write_text(PACKAGE)
    for file in range(TESTS // TESTS_PER_FILE):
        name = "main" if file == 0 else f"t{file}"
        text = f"namespace gen.{name}\n\npub fn double(n: i32) -> i32 {{\n    return n * 2 + 0\n}}\n"
        if file == 0:
            text += "\npub fn main() {}\n"
        for test in range(TESTS_PER_FILE):
            text += f'\ntest "doubles {test}" {{\n    assert double({test}) == {test * 2}\n}}\n'
        (package / f"{name}.blood").write_text(text)
    # Adding a different zero is an edit that every test in the file must survive.
    target, zeros = package / "t7.blood", iter(range(1, 100))
    original = target.read_text()

    def edit_test():
        n = next(zeros)
        target.write_text(original.replace("+ 0", f"+ {n} - {n}"))

    got["tests"], _ = repeat([blood, "test"], package, env, before=forget)
    got["tests edit"], _ = repeat([blood, "test"], package, env, before=edit_test)
    return got


def release_compiler():
    """Clang, from the machine or from tools.sh, and GCC without either. Also
    returns the environment it needs."""
    unpacked = TOOLS / "clang/bin/clang"
    if installed := shutil.which("clang"):
        return installed, {}
    if unpacked.exists():
        return str(unpacked), {"LD_LIBRARY_PATH": CLANG_LIBRARIES}
    return "gcc", {}


def blood_directory():
    version = re.search(r"^BLOOD_VERSION=(.+)$", (REPO / "bench/tools.sh").read_text(), re.M)[1]
    return TOOLS / f"blood-{version}"


def footprint(work, program):
    probe = work / "footprint"
    if not probe.exists():
        run(["cc", "-O2", "-o", probe, RESEARCH / "codegen/footprint.c"], work)
    # The environment is copied into every process, so an empty one keeps the
    # machine's own variables out of the result.
    samples = []
    for _ in range(9):
        text = subprocess.run([probe, "30", program], env={}, capture_output=True, text=True, check=True).stdout
        found = re.fullmatch(r"start ([\d.]+) ms .*resident (\d+) KB, private (\d+) KB\n", text)
        samples.append([float(value) for value in found.groups()])
    # The probe prints 0 when it could not read the memory.
    median = lambda values: statistics.median(values) if min(values) > 0 else None
    start, resident, private = map(median, zip(*samples))
    scale = lambda value, unit: None if value is None else value * unit
    return {"hello": program.stat().st_size, "start": scale(start, 0.001),
            "resident": scale(resident, KB), "private": scale(private, KB)}


def speed_program(work, language, name):
    return work / f"{language}-{name.lower().replace(' ', '-')}"


# With 40 values, the median lies between these with 95% certainty.
TURNS, LOW, HIGH = 40, 13, 26


def compare_speed(work, sugu, blood):
    """Runs the programs of both languages in turns, so load on the machine meets both.
    Adds their medians, and to `sugu` the range of how much of Blood's time it takes."""
    for name, _, expected in SPEED:
        programs = [speed_program(work, "sugu", name)]
        if blood:
            programs.append(speed_program(work, "blood", name))
        for program in programs:
            if answer(program) != expected:
                sys.exit(f"{program} printed {answer(program)}, expected {expected}")
        times = {program: [] for program in programs}
        for turn in range(TURNS):
            for program in programs[::-1] if turn % 2 else programs:
                times[program].append(run([program], REPO)[0])
        sugu[name] = statistics.median(times[programs[0]])
        if blood:
            blood[name] = statistics.median(times[programs[1]])
            ratios = sorted(ours / theirs for ours, theirs in zip(*times.values()))
            sugu[f"{name} range"] = ratios[LOW], ratios[HIGH]


def seconds(value):
    return f"{value * 1000:,.2f} ms" if value < 0.01 else f"{value * 1000:,.1f} ms" if value < 0.1 else f"{value * 1000:,.0f} ms"


def size(value):
    return f"{value / MB:,.1f} MB" if value >= MB else f"{value / KB:,.0f} KB"


# Limit name, measurement, limit, and unit. Limits are copied from DIRECTION.md.
LIMITS = [
    ("Check everything", "check", 0.150, seconds),
    ("Check after a one-line edit", "check edit", 0.010, seconds),
    ("Development build of everything", "dev", 0.200, seconds),
    ("Development build after a one-line edit", "dev edit", 0.025, seconds),
    ("Release build of everything", "release", 2.5, seconds),
    ("Release build after a one-line edit", "release edit", 0.360, seconds),
    ("Compiler peak memory", "memory", 64 * MB, size),
    ("Compiler size", "compiler", 2 * MB, size),
    ("Smallest release program", "hello", 32 * KB, size),
    ("Its start time", "start", 0.0005, seconds),
    ("Its private memory", "private", 104 * KB, size),
    ("Its resident memory", "resident", 1.7 * MB, size),
]
# These have no number in DIRECTION.md, so Blood's result is the limit.
AGAINST_BLOOD = [(f"Speed: {name.lower()}", name) for name, _, _ in SPEED] + [
    (f"Test runner: {TESTS:,} tests", "tests"),
    ("Test runner after a one-line edit", "tests edit"),
]


def print_table(sugu, blood):
    rows = [("", "Limit", "Sugu", "Blood", "Result")]
    limits = LIMITS + [(name, key, blood.get(key), seconds) for name, key in AGAINST_BLOOD]
    for name, key, limit, unit in limits:
        ours, theirs = sugu.get(key), blood.get(key)
        show = lambda value: "unavailable" if value is None else unit(value)
        result = "unavailable" if ours is None or limit is None else "pass" if ours <= limit else "miss"
        if between := sugu.get(f"{key} range"):
            low, high = between
            # A difference that comes and goes with the turns says nothing.
            result = "miss" if low > 1 else "pass" if high <= 1 else "even"
        shown_limit = show(limit) if (name, key) not in AGAINST_BLOOD else "Blood"
        rows.append((name, shown_limit, show(ours), show(theirs), result))
    widths = [max(len(row[i]) for row in rows) for i in range(5)]
    line = lambda row: "| " + " | ".join(cell.ljust(w) if i in (0, 4) else cell.rjust(w)
                                          for i, (cell, w) in enumerate(zip(row, widths))) + " |"
    rule = "| " + " | ".join("-" * w if i in (0, 4) else "-" * (w - 1) + ":" for i, w in enumerate(widths)) + " |"
    print("\n".join([line(rows[0]), rule, *map(line, rows[1:])]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--sugu", action="store_true", help="leave out Blood")
    only_sugu = parser.parse_args().sugu
    if sys.platform != "linux":
        sys.exit("the limits are for Linux amd64")
    # Names the folder, so CARGO_TARGET_DIR can't leave an old compiler at SUGU.
    subprocess.run(["cargo", "build", "--release", "--quiet", "--target-dir", REPO / "target"], cwd=REPO, check=True)
    has_blood = not only_sugu and subprocess.run(["sh", REPO / "bench/tools.sh", TOOLS]).returncode == 0
    TOOLS.mkdir(parents=True, exist_ok=True)
    started, load = time.perf_counter(), os.getloadavg()[0]
    with tempfile.TemporaryDirectory(dir=TOOLS, prefix="work-") as directory:
        work = Path(directory)
        run([sys.executable, RESEARCH / "codegen/gen.py", work / "big"], work)
        sugu = measure_sugu(work)
        blood = measure_blood(work) if has_blood else {}
        compare_speed(work, sugu, blood)
    if sugu["answer"] == sugu["edited answer"]:
        sys.exit("the edit did not change the large program's answer, so a stale build would go unnoticed")
    for key in ("answer", "edited answer"):
        if blood and sugu[key] != blood[key]:
            sys.exit(f"the large programs disagree on the {key}: Sugu {sugu[key]}, Blood {blood[key]}")
    print_table(sugu, blood)
    print(f"\nLoad average {load:.1f} before and {os.getloadavg()[0]:.1f} after, on {os.cpu_count()} processors. "
          f"Took {time.perf_counter() - started:.0f} s.")
    print("Sugu's development times include running the program. Blood's stop after building it.")
    print("Compiler memory covers checking, emitting C and direct builds for Sugu, development builds for Blood.")
    if blood:
        ranges = [(name.lower(), *sugu[f"{name} range"]) for name, _, _ in SPEED]
        print("Sugu's time as a share of Blood's: " + ", ".join(
            f"{name} {low:.1%} to {high:.1%}" for name, low, high in ranges) + ".")
    print(f"Sugu checks the unchanged package in {seconds(sugu['check again'])}.")
    print(f"Sugu's release builds use {sugu['release compiler']}, and take {seconds(sugu['release again'])} when nothing changed. The largest compiler process took {size(sugu['release memory'])}.")


if __name__ == "__main__":
    main()
