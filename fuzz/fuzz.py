"""Attacks the compiler with random programs. See README.md."""

import argparse
import os
import random
import resource
import signal
import re
import subprocess
import sys
import tempfile
import time
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import packages
import rules
import source

REPO = Path(__file__).resolve().parent.parent
KINDS = {"source": source, "rules": rules, "packages": packages}


class Failure(Exception):
    """Sugu did something wrong. The text says what, and shows the program."""


class Sugu:
    """Runs the compiler, and the programs it builds, with limits and in a folder
    of their own."""

    def __init__(self, program, folder):
        self.program, self.folder = program, folder
        keep = {name: os.environ[name] for name in ("PATH", "CC", "LD_LIBRARY_PATH") if name in os.environ}
        self.env = keep | {"XDG_CACHE_HOME": str(folder / "caches"), "TMPDIR": str(folder)}

    def __call__(self, *args, seconds=20):
        """The finished process, or None when it took too long or printed too much."""
        return self.start([self.program, *args], seconds)

    def start(self, command, seconds=20, extra=None):
        def limit():
            resource.setrlimit(resource.RLIMIT_AS, (4 << 30, 4 << 30))
            resource.setrlimit(resource.RLIMIT_FSIZE, (64 << 20, 64 << 20))
            resource.setrlimit(resource.RLIMIT_CORE, (0, 0))

        # Into files, whose size is limited. A pipe would fill this process instead.
        out, err = self.folder / "stdout", self.folder / "stderr"
        with out.open("wb") as stdout, err.open("wb") as stderr:
            try:
                done = subprocess.run(command, cwd=self.folder, env=self.env | (extra or {}), stdin=subprocess.DEVNULL,
                                      stdout=stdout, stderr=stderr, timeout=seconds, preexec_fn=limit)
            except subprocess.TimeoutExpired:
                return None
        if done.returncode == -signal.SIGXFSZ:
            return None
        done.stdout, done.stderr = out.read_bytes(), err.read_bytes()
        return done

    def finished(self):
        """Runs the program that was built last. One that ends normally but leaves memory
        in use gets the status 1, and says so."""
        counter, live = self.folder / "live.so", self.folder / "live"
        if not counter.exists():
            compiler = self.env.get("CC", "cc")
            subprocess.run([compiler, "-shared", "-fPIC", "-O1", REPO / "fuzz/live.c", "-o", counter],
                           env=self.env, check=True)
        ran = self.start(["./program"], extra={"LD_PRELOAD": str(counter), "SUGU_LIVE": str(live)})
        if ran and ran.returncode == 0 and (left := live.read_text()) != "0":
            ran.returncode = 1
            ran.stderr += f"{left} allocations are still in use\n".encode()
        return ran

    def oversized(self, path):
        """Functions that take more stack than their callers assume. A function that calls
        others without looking at the stack counts as small, and 10,000 calls of those
        have to fit in 2.5 MB."""
        emitted = self("emit", "c", path).stdout.decode()
        flags = ["-std=c11", "-O2", "-fstack-clash-protection", "-fstack-usage"]
        counted = f"-DSUGU_COUNTED={int('sugu_text(' in emitted)}"
        # Visible from outside, a function isn't left out where it could be merged.
        visible = re.sub(r"^static (?=[^\n]*\bsugu_fn_)", "", emitted, flags=re.M)
        (self.folder / "program.c").write_text(visible)
        subprocess.run([self.env.get("CC", "cc"), *flags, counted, "-c", "program.c", "-o", "program.o"],
                       cwd=self.folder, env=self.env, check=True, capture_output=True)
        # Function bodies start in the first column, and so do their ends.
        bodies = re.findall(r"^[^\s#/}][^;\n]*\b(sugu_fn_\w+)\([^;\n]*\{\n(.*?)^\}", emitted, re.M | re.S)
        small = {name for name, body in bodies if "sugu_enter(" in body}
        usage = [line.split("\t") for line in (self.folder / "program.su").read_text().splitlines()]
        # GCC may split a function, and names the second part `sugu_fn_x.part.0`.
        found = [(where.split(":")[-1].split(".")[0], int(size), kind) for where, size, kind in usage]
        return [entry for entry in found if entry[0] in small and (entry[1] > 256 or entry[2] == "dynamic")]

    def native(self, path, *options):
        """What a program prints when it is built, or why it wasn't."""
        built = self("build", *options, path, "-o", "program", seconds=60)
        if built is None or built.returncode != 0:
            return b"not built: " + (built.stderr if built else b"took too long or printed too much")
        ran = self.finished()
        if ran is None:
            return b"took too long or printed too much"
        # A crash after the last line would look like a success.
        end = b"" if ran.returncode == 0 else f"exit status {ran.returncode}\n".encode()
        return ran.stdout + ran.stderr + end


def work(kind, seed, seconds, program):
    """Runs one kind of test until the time is up. Returns what it counted, and what
    went wrong first."""
    counts = Counter()
    with tempfile.TemporaryDirectory(prefix="sugu-fuzz-") as folder:
        attack = KINDS[kind].attack(random.Random(seed), Sugu(program, Path(folder)), Failure)
        end = time.monotonic() + seconds
        try:
            while time.monotonic() < end:
                counts.update(next(attack))
        except Failure as failure:
            return kind, counts, f"{kind}, seed {seed}: {failure}"
    return kind, counts, None


def strict_compiler():
    """A release build that also stops at a wrong assumption or an overflow."""
    checks = [f"--config=profile.release.{name}=true" for name in ("debug-assertions", "overflow-checks")]
    target = REPO / "target/fuzz"
    subprocess.run(["cargo", "build", "--release", "--quiet", "-p", "sugu", "--target-dir", target, *checks],
                   cwd=REPO, check=True)
    return target / "release/sugu"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kinds", nargs="*", metavar="KIND", help=f"any of {', '.join(KINDS)}; all without one")
    parser.add_argument("--seconds", type=float, default=30)
    parser.add_argument("--seed", type=int, help="where to start; a failure names its own")
    parser.add_argument("--sugu", type=Path, help="test this program instead of building one")
    options = parser.parse_args()
    kinds = options.kinds or list(KINDS)
    if unknown := set(kinds) - set(KINDS):
        parser.error(f"there is no {', '.join(unknown)}")
    seed = options.seed if options.seed is not None else random.randrange(10**6)
    program = (options.sugu or strict_compiler()).resolve()

    workers = max(len(kinds), min(8, os.cpu_count() or 1))
    print(f"seed {seed}, {workers} at a time for {options.seconds:.0f} seconds", flush=True)
    with ProcessPoolExecutor(workers) as pool:
        # The first worker of a kind starts with the seed itself, so a failure
        # comes back when its kind and seed are given.
        jobs = [pool.submit(work, kinds[n % len(kinds)], seed + n // len(kinds), options.seconds, program)
                for n in range(workers)]
        results = [job.result() for job in jobs]
    for kind in kinds:
        total = sum((counts for name, counts, _ in results if name == kind), Counter())
        print(f"{kind}: " + ", ".join(f"{count:,} {what}" for what, count in total.items()))
    failures = [failure for *_, failure in results if failure]
    for failure in failures:
        print(f"\n{failure}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
