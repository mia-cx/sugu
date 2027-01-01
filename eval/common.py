"""Shared by the evals: the model API with its request ledger, the sandbox, languages."""

import fcntl
import json
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
EVAL = ROOT / "eval"
RESULTS = EVAL / "results"
TOOLS = pathlib.Path(os.environ.get("SUGU_EVAL_TOOLS", pathlib.Path.home() / ".cache/sugu-eval/tools"))
API = os.environ.get("ANTHROPIC_BASE_URL", "https://api.anthropic.com").rstrip("/") + "/v1"
EXT = {"sugu": "sg", "lua": "lua", "rust": "rs", "typescript": "ts"}
# Input, cache read and output price per million tokens, December 2026. A cache write
# costs 1.25 times the input price.
PRICES = {
    "claude-haiku-5-5": (0.10, 0.01, 0.50),
    "claude-sonnet-5-6": (2.00, 0.10, 10.00),
    "claude-opus-5-6": (4.00, 0.20, 20.00),
}
MAX_REQUESTS = 300
MEMORY = "2G"  # for one command with everything it starts
TSC = ["/opt/node/bin/node", "/opt/typescript/lib/tsc.js", "--noEmit", "--strict", "--pretty", "false",
       "--target", "esnext", "--module", "nodenext", "--allowImportingTsExtensions", "--erasableSyntaxOnly"]


def headers():
    key, token = os.environ.get("ANTHROPIC_API_KEY"), os.environ.get("ANTHROPIC_AUTH_TOKEN")
    if token:
        auth = {"authorization": f"Bearer {token}"}
    elif key:
        auth = {"x-api-key": key}
    else:
        raise SystemExit("Set ANTHROPIC_API_KEY or ANTHROPIC_AUTH_TOKEN.")
    return {**auth, "anthropic-version": "2023-06-01", "content-type": "application/json",
            "user-agent": "token-eval/1"}


class Refused(RuntimeError):
    """An answer from the API that isn't a success, so nothing was billed."""

    def __init__(self, code, text):
        super().__init__(f"{code}: {text}")
        self.code = code


BUSY = (429, 500, 502, 503, 529)


def api(path, body, attempts=8, timeout=600):
    request = urllib.request.Request(f"{API}/{path}", json.dumps(body).encode(), headers())
    for attempt in range(attempts):
        try:
            with urllib.request.urlopen(request, timeout=timeout) as response:
                return json.load(response)
        except urllib.error.HTTPError as error:
            if error.code not in BUSY or attempt == attempts - 1:
                raise Refused(error.code, error.read().decode()[:500]) from None
        except (urllib.error.URLError, TimeoutError):
            if attempt == attempts - 1:
                raise
        time.sleep(2**attempt)


def spend(model):
    """Counts one request against the model's limit, across every run on this machine."""
    RESULTS.mkdir(exist_ok=True)
    with open(RESULTS / "ledger.json", "a+") as file:
        fcntl.flock(file, fcntl.LOCK_EX)
        file.seek(0)
        ledger = json.loads(file.read() or "{}")
        if ledger.get(model, 0) >= MAX_REQUESTS:
            raise RuntimeError(f"{model} has used its {MAX_REQUESTS} requests")
        ledger[model] = ledger.get(model, 0) + 1
        file.truncate(0)
        file.write(json.dumps(ledger))


def ask(model, system, messages, effort="medium"):
    """One reply: its content blocks, its text, and its token counts."""
    spend(model)
    body = {
        "model": model,
        "max_tokens": 32000,
        "output_config": {"effort": effort},
        "messages": messages,
        "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
    }
    response = api("messages", body)
    usage = response["usage"]
    tokens = {
        "input": usage["input_tokens"],
        "cache_write": usage.get("cache_creation_input_tokens") or 0,
        "cache_read": usage.get("cache_read_input_tokens") or 0,
        "output": usage["output_tokens"],
        "thinking": (usage.get("output_tokens_details") or {}).get("thinking_tokens") or 0,
        "stop": response["stop_reason"],
    }
    text = "".join(b["text"] for b in response["content"] if b["type"] == "text")
    return response["content"], text, tokens


def count(model, text):
    """Tokens in a text, by the model's own tokenizer."""
    size = lambda t: api("messages/count_tokens", {"model": model, "messages": [{"role": "user", "content": t}]})
    return size(text + "\nx")["input_tokens"] - size("x")["input_tokens"]


def overhead(model):
    """Tokens that the way to the API adds to every request, which no agent wrote."""
    messages = [{"role": "user", "content": "Reply with ok."}]
    counted = api("messages/count_tokens", {"model": model, "messages": messages})["input_tokens"]
    spend(model)
    used = api("messages", {"model": model, "max_tokens": 1000, "messages": messages})["usage"]
    return used["input_tokens"] - counted


def build_tools():
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=ROOT, check=True)
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=EVAL / "modules", check=True)
    for binary in (ROOT / "target/release/sugu", EVAL / "modules/target/release/sugu-modules"):
        # Replaced in one step, because another eval may be running the old one.
        fresh = TOOLS / "sugu" / f"{binary.name}.{os.getpid()}"
        shutil.copy(binary, fresh)
        fresh.replace(TOOLS / "sugu" / binary.name)


def sandbox(work, command, timeout, *, tools=None, tmp=None):
    """Return (exit status or None, stdout, stderr) of a command run without network or files.
    A process that takes too much memory is killed, and only that one. `/tmp` starts empty,
    unless `tmp` is a folder that keeps it between commands."""
    limit = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "-p", f"MemoryMax={MEMORY}", "-p", "MemorySwapMax=0"]
    process = subprocess.Popen([*limit, str(EVAL / "sandbox.sh"), str(work), str(tools or TOOLS), str(tmp or ""), *command],
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, errors="replace",
                               start_new_session=True)
    try:
        out, err = process.communicate(timeout=timeout)
        return process.returncode, out, err
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, 9)
        process.communicate()
        return None, "", f"timed out after {timeout} seconds"


class Work(tempfile.TemporaryDirectory):
    """A temporary folder that a sandbox can mount, holding the given files."""

    def __init__(self, files):
        super().__init__(prefix="sugu-eval-", ignore_cleanup_errors=True)
        for name, text in files.items():
            path = pathlib.Path(self.name) / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)


def compare(out, expected):
    """None when the output matches, else the first difference."""
    got, want = ([line.rstrip() for line in text.rstrip().splitlines()] for text in (out, expected))
    if got == want:
        return None
    for index, line in enumerate(want):
        if index >= len(got):
            return f"The output stops after line {index}; line {index + 1} should be `{line}`."
        if got[index] != line:
            return f"Output line {index + 1} is `{got[index]}`; it should be `{line}`."
    return f"The output has {len(got)} lines; it should have {len(want)}."


def extract(reply):
    """The program in a reply. A second block, if any, tends to show its output."""
    blocks = re.findall(r"```[\w+-]*\n(.*?)```", reply, re.S)
    return blocks[0] if blocks else reply


def versioned(mark):
    """`today.md` for one version: the lines without a mark before `|`, and those with its own."""
    lines = []
    for line in reference("today").splitlines():
        only = re.match(r"([abc]+)\|", line)
        if not only or mark in only[1]:
            lines.append(line[only.end():] if only else line)
    return lines


def reference(*parts):
    return "".join((EVAL / "reference" / f"{p}.md").read_text() for p in parts)
