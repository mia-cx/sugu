"""Compares decimal numbers in Sugu with Python's, digit for digit.

    python3 fuzz/float.py --seconds 20
    python3 fuzz/float.py --seed 1234      # a failure again

Python uses the same binary64 numbers, and the rules in docs/alpha.md decide the rest here. The
interpreter and the C compiler that `CC` names must both give what they say, on every system.
The numbers include halves, powers of two, the limits of `Int` and the smallest and
largest ones. An operation that would panic is left out, and tests/panic covers those.
"""

import argparse
import math
import os
import random
import struct
import subprocess
import sys
import tempfile
import time
from decimal import ROUND_HALF_EVEN, Decimal, getcontext
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LARGEST = sys.float_info.max
SPECIAL = [0.0, -0.0, 1.0, 0.5, 2.5, 5e-324, LARGEST, sys.float_info.min, 2147483647.5, 2147483648.5,
           1e16, 9999999999999998.0, 1e-4, 9.999999999999999e-5]
ROWS = 2000
# What the program calculates with a, b and c, and how to write the result.
RESULTS = ["a + b", "a - b", "a * b", "a / b", "a % b", "a * b + c", "Float#sqrt(a)"]
WHOLE = ["Float#round(a)", "Float#floor(a)", "Float#ceil(a)"]
# Every number that a Float can be has at most this many digits.
getcontext().prec = 1200


def number(random):
    kind = random.random()
    if kind < 0.3:
        value = struct.unpack("d", struct.pack("Q", random.getrandbits(64)))[0]
        return value if math.isfinite(value) else 1.5
    if kind < 0.5:
        most = 10 ** random.randint(1, 17)
        return random.randint(-most, most) / random.choice([1, 2, 3, 4, 8, 10, 100, 1000])
    if kind < 0.6:
        return random.choice([1, -1]) * math.ldexp(1.0, random.randint(-1074, 1023))
    if kind < 0.7:
        return random.choice([1, -1]) * random.choice(SPECIAL)
    if kind < 0.85:
        return round(random.uniform(-1000, 1000), random.randint(0, 6))
    return (2 * random.randint(-(10**6), 10**6) + 1) / 2 ** random.randint(1, 12)


def spelled(value):
    """The fewest digits that read back, with a point or an exponent."""
    if value == 0:
        return "0.0"
    texts = (f"{abs(value):.{after}e}" for after in range(17))
    digits, exponent = next(text for text in texts if float(text) == abs(value)).split("e")
    sign, digits, exponent = "-" * (value < 0), digits.replace(".", ""), int(exponent)
    if not -4 <= exponent <= 15:
        return f"{sign}{digits[0]}{'.' * (len(digits) > 1)}{digits[1:]}e{exponent}"
    if exponent < 0:
        return f"{sign}0.{'0' * (-exponent - 1)}{digits}"
    digits = digits.ljust(exponent + 1, "0")
    return f"{sign}{digits[:exponent + 1]}.{digits[exponent + 1:] or '0'}"


def fixed(value, digits):
    text = f"{abs(Decimal(value).quantize(Decimal(1).scaleb(-digits), rounding=ROUND_HALF_EVEN)):f}"
    return "-" * (value < 0 and any(digit in "123456789" for digit in text)) + text


def nearest(value):
    """Exact, with a half away from zero."""
    whole = math.trunc(value)
    rest = value - whole if abs(value) < 2**53 else 0
    return whole + (rest >= 0.5) - (rest <= -0.5)


def expected(a, b, c):
    """The results in the order of `RESULTS` and `WHOLE`, or None for a panic."""
    product = a * b
    results = [a + b, a - b, product, a / b if b else math.nan, math.fmod(a, b) if b else math.nan,
               product + c if math.isfinite(product) else math.nan, math.sqrt(a) if a >= 0 else math.nan]
    whole = [nearest(a), math.floor(a), math.ceil(a)]
    return ([spelled(result) if math.isfinite(result) else None for result in results]
            + [str(n) if -(2**31) <= n < 2**31 else None for n in whole])


def program():
    """Reads a, b, c, a number of digits and which operations it can do. Writes one line."""
    lines = []
    for at, result in enumerate(RESULTS + WHOLE):
        convert = "fromFloat" if result in RESULTS else "fromInt"
        lines += [f"if String#byteAt(parts[4], {at}) == 49 {{",
                  f"Array#push(&mut out, String#{convert}({result}))", "}"]
    return f"""import std::text
import std::input

fn main() {{
    while true {{
        match input#line() {{
            Some(line) => match row(line) {{
                Ok(text) => print(text)
                Err(reason) => print(reason)
            }}
            None => return
        }}
    }}
}}

fn row(line: String) -> Result<String, String> {{
    let parts = text#split(line, separator: " ")
    let a = try text#parseFloat(parts[0])
    let b = try text#parseFloat(parts[1])
    let c = try text#parseFloat(parts[2])
    let digits = try text#parseInt(parts[3])
    let out = [String#fromFloat(a), String#fixed(-a, digits: digits)]
    {chr(10).join(lines)}
    if a < b {{ Array#push(&mut out, "less") }}
    if a <= b {{ Array#push(&mut out, "not more") }}
    if a == b {{ Array#push(&mut out, "same") }}
    return Ok(String#join(&out, " "))
}}
"""


def compare(commands, seed):
    """What differs first, or None."""
    source, given, wanted = random.Random(seed), [], []
    for _ in range(ROWS):
        a, b, c = (number(source) for _ in range(3))
        digits, results = source.choice([0, 1, 2, 3, 10, 40, 100]), expected(a, b, c)
        mask = "".join("0" if result is None else "1" for result in results)
        given.append(f"{a!r} {b!r} {c!r} {digits} {mask}")
        order = [name for name, holds in (("less", a < b), ("not more", a <= b), ("same", a == b)) if holds]
        wanted.append(" ".join([spelled(a), fixed(-a, digits), *filter(None, results), *order]))
    for name, command in commands.items():
        ran = subprocess.run(command, input="\n".join(given) + "\n", capture_output=True, text=True, timeout=60)
        got = ran.stdout.splitlines()
        for row, one, other in zip(given, got, wanted):
            if one != other:
                return f"seed {seed}, {name}: {row}\ngot:      {one}\nexpected: {other}"
        if len(got) != ROWS or ran.returncode:
            return f"seed {seed}, {name}: status {ran.returncode} after {len(got)} lines\n{ran.stderr[:500]}"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--seconds", type=float, default=20)
    parser.add_argument("--seed", type=int, help="try only these numbers")
    options = parser.parse_args()
    subprocess.run(["cargo", "build", "--release", "--quiet", "-p", "sugu"], cwd=REPO, check=True)
    sugu = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target")).resolve() / "release/sugu"

    seed, rows = options.seed if options.seed is not None else random.randrange(10**9), 0
    end = time.monotonic() + options.seconds
    with tempfile.TemporaryDirectory(prefix="sugu-float-") as folder:
        path, built = Path(folder) / "a.sg", Path(folder) / "native"
        path.write_text(program())
        subprocess.run([sugu, "build", path, "-o", built], check=True)
        while True:
            if failure := compare({"interpreter": [sugu, "--interpret", path], "native": [built], "direct": [sugu, "direct", path]}, seed):
                sys.exit(failure)
            seed, rows = seed + 1, rows + ROWS
            if options.seed is not None or time.monotonic() > end:
                break
    print(f"{rows:,} rows of {len(RESULTS + WHOLE) + 2} results, all as in Python, in all three ways.")


if __name__ == "__main__":
    main()
