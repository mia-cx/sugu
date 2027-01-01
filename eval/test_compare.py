"""Offline checks for the public comparison using real compilers and scripted replies."""

import argparse
import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import compare
import early_draft
import effort
import round_five
import versions


class Comparison(unittest.TestCase):
    def test_tmp_lasts_for_one_attempt_and_the_next_starts_with_its_own(self):
        def answer(path, body, **kwargs):
            commands = ["echo x >> /tmp/kept", "wc -l < /tmp/kept"]
            return {"model": body["model"], "usage": {"input_tokens": 10, "output_tokens": 4},
                    "stop_reason": "tool_use", "content": [
                        *({"type": "tool_use", "name": "bash", "id": str(i), "input": {"command": c}}
                          for i, c in enumerate(commands)),
                        {"type": "tool_use", "name": "submit", "id": "2", "input": {}}]}

        args = argparse.Namespace(model=versions.MODEL, effort="medium", version=compare.ROUND_FIVE, versions=False)
        with tempfile.TemporaryDirectory() as folder, patch.object(compare.common, "api", answer), \
                patch.object(compare.common, "spend"):
            purse = compare.Purse(1, Path(folder) / "requests.jsonl")
            for _ in range(2):
                run = compare.session(compare.Task("002-seed-tags"), "sugu", args, purse,
                                      {"main.sg": "fn main() {}\n"}, "Build it.", False)
                self.assertEqual([c["output"] for c in run["commands"]], ["", "1\n"])

    def test_effort_restarts_all_four_attempts_with_the_same_prompt_and_order(self):
        requests = []

        def answer(path, body, **kwargs):
            if path == "messages/count_tokens":
                return {"input_tokens": 10}
            probe = body["max_tokens"] == 2000
            prompt = body["system"][0]["text"]
            main = "main.rs" if "`main.rs`" in prompt else "main.sg"
            if not probe:
                requests.append((main, body["output_config"]["effort"], prompt, body["messages"][0]["content"]))
                if main == "main.sg" and len([m for m, *_ in requests if m == main]) == 2:
                    raise TimeoutError
            command = f"ls /opt/sugu >> {main}; printf '%08001d' 0; echo error >&2"
            return {"model": body["model"], "usage": {"input_tokens": 10, "output_tokens": 4},
                    "stop_reason": "tool_use", "content": [
                        {"type": "tool_use", "name": "bash", "id": "1", "input": {"command": command}},
                        {"type": "tool_use", "name": "submit", "id": "2", "input": {}}]}

        with tempfile.TemporaryDirectory() as folder, patch.object(compare, "RESULTS", Path(folder)), \
                patch.object(compare.common, "api", answer), patch.object(compare.common, "spend"), \
                patch.object(early_draft, "families", return_value=["002-seed-tags"]), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            with patch.object(sys, "argv", ["compare.py", "--compare-effort"]):
                with self.assertRaisesRegex(SystemExit, "Interrupted"):
                    compare.main()
            first = next(Path(folder).glob("*5-5.jsonl"))
            compare.report(first)
            self.assertIn("No decision", output.getvalue())
            with patch.object(sys, "argv", ["compare.py", "--resume", str(first)]):
                compare.main()
            records = list(compare.lines(max(Path(folder).glob("*5-5.jsonl"))))
            self.assertCountEqual([r["lang"] for r in records], ["sugu", "rust"])
            for record in records:
                main = compare.MAIN[record["lang"]]
                calls = [(level, prompt, brief) for m, level, prompt, brief in requests if m == main]
                self.assertEqual([level for level, *_ in calls], ["medium", "low"] * 2)
                self.assertEqual(len({(p, b) for _, p, b in calls}), 1)
                for arm, run in record["attempts"].items():
                    self.assertEqual(run["effort"], arm)
                    self.assertEqual(run["files"][main], "sugu-519548a\n")
                    self.assertEqual(run["commands"][0]["output"], "0" * 4000 + "\n[left out]\n" + "0" * 3994 + "error\n")
                self.assertNotIn("change", record)

    def test_effort_compares_savings_within_tasks_and_requires_completion(self):
        def rows(ratio, misses=0):
            return [early_draft.family([((1, True), (ratio, i >= misses))]) for i in range(33)]

        for sugu, rust, expected in [
            (rows(0.7), rows(0.9), "low effort helps Sugu more"),
            (rows(0.9), rows(0.7), "low effort helps Rust more"),
            (rows(0.7), rows(0.7), "similar benefit"),
            (rows(1.3), rows(1.3), "worse for both"),
            (rows(0.7, 2), rows(0.9), "unresolved"),
            (rows(1), rows(1), "unresolved"),
            (rows(0.7, 33), rows(0.9), "no decision: undefined price"),
        ]:
            self.assertEqual(effort.assess(sugu, rust)[0], expected)
        # A large task effect cancels only when the languages stay paired.
        varied = [early_draft.family([((1, True), (x, True))]) for x in [0.2, 1.8, 1] * 11]
        self.assertEqual(effort.assess(varied, varied)[1], (1, 1, 1))
        low, high = effort.assess(varied, varied[::-1])[1][1:]
        self.assertLess(low, 1)
        self.assertGreater(high, 1)

    def test_round_five_uses_the_same_pinned_tools_for_all_languages_and_both_stages(self):
        def answer(path, body, **kwargs):
            if path == "messages/count_tokens":
                return {"input_tokens": 10}
            prompt = body["system"][0]["text"]
            main = next(name for name in compare.MAIN.values() if f"`{name}`" in prompt)
            command = f"ls /opt/sugu >> {main}"
            return {"model": body["model"], "usage": {"input_tokens": 10, "output_tokens": 4},
                    "stop_reason": "tool_use", "content": [
                        {"type": "tool_use", "name": "bash", "id": "1", "input": {"command": command}},
                        {"type": "tool_use", "name": "submit", "id": "2", "input": {}}]}

        with tempfile.TemporaryDirectory() as folder, patch.object(compare, "RESULTS", Path(folder)), \
                patch.object(compare.common, "api", answer), patch.object(compare.common, "spend"), \
                patch.object(early_draft, "families", return_value=["002-seed-tags"]), \
                patch.object(sys, "argv", ["compare.py", "--round-five"]), contextlib.redirect_stdout(io.StringIO()):
            compare.main()
            records = list(compare.lines(next(Path(folder).glob("*5-5.jsonl"))))
            self.assertCountEqual([(r["lang"], r["trial"]) for r in records], [(l, t) for l in compare.LANGS for t in (1, 2)])
            for record in records:
                main = compare.MAIN[record["lang"]]
                self.assertEqual(record["build"]["files"][main], "sugu-519548a\n")
                self.assertEqual(record["change"]["files"][main], "sugu-519548a\nsugu-519548a\n")
                self.assertFalse(record["change"]["commands"][0]["copy_only"])

    def test_round_five_counts_each_charge_once_and_keeps_failures_separate(self):
        def record(task, costs, complete=True, commands=()):
            return {"task": task, "build": {"result": {"complete": complete}, "commands": commands,
                    "requests": [{"output": cents, "cost": cents / 100} for cents in costs]}}

        copy = {"reply": 1, "source_changed": True, "copy_only": True}
        edit = {"reply": 2, "source_changed": True, "copy_only": False}
        changed = record("002-seed-tags", [2, 4, 6], commands=[copy, edit])
        failed = record("019-bell-strips", [8], False, [copy])
        untouched = record("001-pickup-slate", [5])
        rows = [changed, failed, untouched]
        for actual, expected in zip(round_five.contributions(rows, pooled=True), [4, 3.5, 2, 3], strict=True):
            self.assertAlmostEqual(actual, expected)
        # 001 is alone in its cell and gets twice the weight of each other task.
        for actual, expected in zip(round_five.contributions(rows), [8 / 3, 4, 4 / 3, 2], strict=True):
            self.assertAlmostEqual(actual, expected)
        self.assertTrue(round_five.split(failed["build"])[1])

    def test_round_five_needs_agreement_even_after_omitting_a_family(self):
        above, below, within = (1.16, 1.5), (0.7, 0.86), (1 / 1.15, 1.15)
        for balanced, pooled, omitted, expected in [
            (above, above, above, "above"), (below, below, below, "below"), (within, within, within, "within"),
            (above, within, above, "unresolved"), (above, above, (1.15, 1.5), "unresolved"),
            (below, below, None, "unresolved"),
        ]:
            study = {"interval": balanced, "pooled": {"interval": pooled},
                     "without": {"one": {"interval": balanced, "pooled": {"interval": omitted}}}}
            self.assertEqual(round_five.outcome(study), expected)

    def test_round_five_reports_a_price_gap_only_for_the_full_plan(self):
        names = early_draft.families()
        options = dict(model=versions.MODEL, effort="medium", version="519548a", harness="test", langs=list(compare.LANGS))
        setup = {"sugu": {"519548a": compare.ROUND_FIVE_SHA256},
                 "options": options | dict(round_five=True, versions=False, early_draft=False, paired=False,
                                           tasks=",".join(names), trials=2, max_dollars=15)}

        def session(cost):
            return {"requests": [{"model": versions.MODEL, "cost": cost, "output": 10}], "lost": [], "end": "submitted",
                    "commands": [{"reply": 1, "source_changed": True, "copy_only": False}],
                    "result": {"complete": True, "broke": [], "passed_before": 1}}

        records = [options | dict(task=t, trial=i, lang=lang, build=session(0.02 if lang == "sugu" else 0.01),
                                  change=session(0.01)) for t in names for i in (1, 2) for lang in compare.LANGS]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "run.jsonl"
            path.with_suffix(".setup.json").write_text(json.dumps(setup))
            path.with_suffix(".requests.jsonl").write_text('{"settled":0,"cost":5.95}\n')
            for rows, expected in [(records, "Inspect matched examples for editing reply"),
                                   (records[:-1], "No decision"), (records + records[:1], "No decision")]:
                path.write_text("".join(json.dumps(r) + "\n" for r in rows))
                with contextlib.redirect_stdout(io.StringIO()) as output:
                    round_five.report(path, draws=20)
                self.assertIn(expected, output.getvalue())

    def test_early_draft_charges_failures_and_keeps_repeats_together(self):
        def result(ratios, missed=()):
            pairs = [((1, True), (ratio, i not in missed)) for i, ratio in enumerate(ratios)]
            return early_draft.assess([early_draft.family(pairs[i:i + 2]) for i in range(0, 66, 2)])

        self.assertEqual(result([0.8] * 66)[0], "better")
        self.assertEqual(result([1.25] * 66)[0], "worse")
        self.assertEqual(result([0.8] * 66, range(4))[0], "undecided")
        self.assertEqual(result([0.8] * 66, range(66))[0], "undecided")
        # A lower geometric mean alone can't outweigh unchanged total cost.
        self.assertEqual(result([0.4, 1.6] * 33)[0], "undecided")
        # Separating the same high and low costs by task widens the interval.
        together = result([0.4, 1.58] * 33)
        apart = result([0.4] * 33 + [1.58] * 33)
        self.assertAlmostEqual(together[1][0], apart[1][0])
        self.assertEqual((together[0], apart[0]), ("better", "undecided"))

    def test_guide_trials_change_only_the_prompt_and_count_backups_separately(self):
        for flag, variant, version in [("--early-draft", "early", "d4dd7f3"), ("--guide-example", "example", "519548a")]:
            with self.subTest(flag=flag):
                self.check_guide_pair(flag, variant, version)

    def check_guide_pair(self, flag, variant, version):
        prompts = []

        def answer(path, body, **kwargs):
            if path == "messages/count_tokens":
                return {"input_tokens": 10}
            first = len(body["messages"]) == 1
            if first:
                prompts.append(body["system"][0]["text"])
            command = "cp main.sg backup.sg" if first else "ls /opt/sugu > main.sg"
            blocks = [{"type": "tool_use", "name": "bash", "id": "1", "input": {"command": command}}]
            if not first:
                blocks.append({"type": "tool_use", "name": "submit", "id": "2", "input": {}})
            return {"model": body["model"], "usage": {"input_tokens": 10, "output_tokens": 4},
                    "stop_reason": "tool_use", "content": blocks}

        name = "003-spine-break"
        with tempfile.TemporaryDirectory() as folder, patch.object(compare, "RESULTS", Path(folder)), \
                patch.object(compare.common, "api", answer), patch.object(compare.common, "spend"), \
                patch.object(early_draft, "families", return_value=[name]), \
                patch.object(sys, "argv", ["compare.py", flag]), contextlib.redirect_stdout(io.StringIO()):
            compare.main()
            path = next(Path(folder).glob("*5-5.jsonl"))
            first, second = compare.lines(path)
            setup = json.loads(path.with_suffix(".setup.json").read_text())
            control, changed = [setup["prompts"][arm][name + " sugu"] for arm in ("control", variant)]
            self.assertEqual(prompts[1:], [control, changed, changed, control])
            if variant == "early":
                addition = "\n" + early_draft.SENTENCE + "\n"
                anchor = "# Writing Sugu\n"
            else:
                addition = (compare.EVAL / "guide-example.md").read_text()
                anchor = "by the order of its fields.\n"
            self.assertNotIn(addition, control)
            self.assertEqual(changed, control.replace(anchor, anchor + addition))
            self.assertNotEqual(control, changed)
            for record in (first, second):
                for run in record["attempts"].values():
                    self.assertEqual(run["files"]["main.sg"], f"sugu-{version}\n")
                    self.assertEqual(early_draft.before_edit(run, False), (0, 0, False))
                    self.assertEqual(early_draft.before_edit(run, True), (1, 4, False))

    def test_long_replies_include_the_edit_and_ignore_a_backup(self):
        run = {"requests": [{"output": n} for n in (4000, 3999, 5000, 6000, 7000)],
               "commands": [{"reply": 1, "source_changed": True, "copy_only": True},
                            {"reply": 4, "source_changed": True, "copy_only": False}]}
        self.assertEqual(early_draft.long_replies(run), (18999, 11000))
        self.assertEqual(early_draft.long_replies(run | {"commands": []}), (25999, 18000))
        short = {"requests": run["requests"][:2], "commands": []}
        self.assertEqual(early_draft.long_replies(short), (7999, 0))

    def test_example_requires_every_pair_and_the_planned_prompts(self):
        names = early_draft.families()
        options = dict(model=versions.MODEL, effort="medium", version="519548a", harness="test", langs=["sugu"])
        control = compare.system(compare.Task(names[0]), "sugu", "519548a", True)
        addition = early_draft.EXAMPLE_FILE.read_text()
        example = control.replace("\n[Cookbook]", addition + "\n[Cookbook]")
        prompts = {arm: {name + " sugu": prompt for name in names}
                   for arm, prompt in [("control", control), ("example", example)]}
        setup = {"sugu": {"519548a": compare.ROUND_FIVE_SHA256}, "prompts": prompts,
                 "options": options | dict(guide_example=True, tasks=",".join(names), trials=2, max_dollars=6)}

        def pair(name, trial):
            attempts = {}
            for arm in versions.order(names, trial, compare.SEED, ("control", "example"))[name]:
                cost = 0.02 if arm == "control" else 0.01
                attempts[arm] = {"requests": [{"model": versions.MODEL, "cost": cost, "output": 4000}],
                                 "commands": [], "lost": [], "end": "submitted", "result": {"complete": True}}
            return options | dict(task=name, trial=trial, lang="sugu", input=compare.Task(name).meta["input"], attempts=attempts)

        records = [pair(name, trial) for name in names for trial in (1, 2)]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "run.jsonl"
            path.with_suffix(".requests.jsonl").write_text('{"settled":0,"cost":2}\n')

            def report(rows):
                path.with_suffix(".setup.json").write_text(json.dumps(setup))
                path.write_text("".join(json.dumps(r) + "\n" for r in rows))
                with contextlib.redirect_stdout(io.StringIO()) as output:
                    compare.report(path)
                return output.getvalue()

            summary = report(records)
            self.assertIn("Decision: better", summary)
            self.assertIn("json input: $1.20000, 60/60 complete", summary)
            self.assertIn("text input: $0.12000, 6/6 complete", summary)
            self.assertIn("No decision", report(records[:-1]))
            prompts["example"][names[0] + " sugu"] = control
            self.assertIn("No decision", report(records))

    def test_savings_include_failures_and_allow_one_fewer_completion(self):
        edited = {"requests": [{"cost": 1}, {"cost": 9}], "commands": [{"reply": 2, "source_changed": True}],
                  "result": {"complete": True}, "draft_complete": False}
        failed = {"requests": [{"cost": 7}], "commands": [], "result": {"complete": False}}
        self.assertEqual(versions.totals([edited, failed]), (17, 1, 8, 1, 0))
        for old, new, expected in [
            ((60, 3), (34, 2), "better"), ((34, 2), (60, 3), "worse"),
            ((60, 3), (35, 2), "undecided"), ((60, 3), (10, 1), "undecided"),
            ((60, 0), (10, 1), "undecided"),
        ]:
            with self.subTest(old=old, new=new):
                self.assertEqual(versions.decision(old, new), expected)

    def test_versions_restart_both_halves_of_an_interrupted_pair(self):
        prompts = []

        def answer(path, body, **kwargs):
            if path == "messages/count_tokens":
                return {"input_tokens": 10}
            prompts.append(body["system"][0]["text"])
            if len(prompts) == 3:
                raise TimeoutError
            command = "ls /opt/sugu >> main.sg; grep -c 'input#all' /opt/docs/alpha.md >> main.sg"
            return {"model": body["model"], "usage": {"input_tokens": 10, "output_tokens": 4},
                    "stop_reason": "tool_use", "content": [
                        {"type": "tool_use", "name": "bash", "id": "1", "input": {"command": command}},
                        {"type": "tool_use", "name": "submit", "id": "2", "input": {}}]}

        with tempfile.TemporaryDirectory() as folder, patch.object(compare, "RESULTS", Path(folder)), \
                patch.object(compare.common, "api", answer), patch.object(compare.common, "spend"), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            with patch.object(sys, "argv", ["compare.py", "--versions", "--tasks", "002-seed-tags"]):
                with self.assertRaisesRegex(SystemExit, "Interrupted"):
                    compare.main()
            first = next(Path(folder).glob("*5-5.jsonl"))
            compare.report(first)
            self.assertIn("No decision", output.getvalue())
            with patch.object(sys, "argv", ["compare.py", "--resume", str(first)]):
                compare.main()
            records = list(compare.lines(max(Path(folder).glob("*5-5.jsonl"))))
            self.assertEqual(len(records), 3)
            self.assertEqual(prompts[1:3], prompts[3:5])
            self.assertEqual(len(prompts), 9)  # probe, interrupted pair, three fresh pairs
            self.assertNotIn("input#all", prompts[3])
            self.assertIn("input#all", prompts[4])
            self.assertEqual(prompts[5:7], prompts[3:5][::-1])
            for record in records:
                old = record["attempts"][versions.OLD]
                new = record["attempts"][versions.NEW]
                self.assertEqual(old["draft"]["main.sg"], "sugu-560dec1\n0\n")
                self.assertRegex(new["draft"]["main.sg"], r"^sugu-1c09b89\n[1-9]\d*\n$")
                self.assertFalse(new["draft_complete"])

    def test_gateway_delay_does_not_spend_agent_time(self):
        body = {"model": "claude-haiku-5-5", "max_tokens": 2000}
        now = 0

        def wait(seconds):
            nonlocal now
            now += seconds

        def busy_then_ok(*args, **kwargs):
            wait(4)
            if now == 4:
                raise compare.common.Refused(503, "busy")
            return {"usage": {"input_tokens": 10, "output_tokens": 4}}

        with patch.object(compare.common, "spend"), patch.object(compare.time, "monotonic", lambda: now), \
                patch.object(compare.time, "sleep", wait), patch.object(compare.common, "api", busy_then_ok):
            clock = compare.Clock(6)
            _, usage = compare.reply(body, compare.Purse(1), [], 0, clock)
            self.assertEqual(clock.left(), 2)
            self.assertEqual(usage["failed_tries"], 1)

    def test_lost_reply_keeps_its_reservation_and_invalidates_the_block(self):
        purse, lost = compare.Purse(1), []
        with patch.object(compare.common, "spend"), patch.object(compare.common, "api", side_effect=TimeoutError):
            with self.assertRaises(TimeoutError):
                compare.reply({"model": "claude-haiku-5-5", "max_tokens": 2000}, purse, lost, 0, compare.Clock(6))
        self.assertEqual(len(lost), 1)
        self.assertAlmostEqual(purse.left, 1 - lost[0])
        self.assertFalse(compare.whole({"change": {"end": "out of time", "lost": lost}}))

    def test_pair_and_resume(self):
        prompts = []

        def answer(path, body, **kwargs):
            if path == "messages/count_tokens":
                return {"input_tokens": 10}
            prompt = body["messages"][0]["content"]
            prompts.append(prompt)
            label = "lookup" if prompt.startswith(compare.LOOKUP) else "ordinary"
            command = f"echo {label} >> main.sg"
            return {"model": body["model"], "usage": {"input_tokens": 10, "output_tokens": 4},
                    "stop_reason": "tool_use", "content": [
                        {"type": "tool_use", "name": "bash", "id": "1", "input": {"command": command}},
                        {"type": "tool_use", "name": "submit", "id": "2", "input": {}}]}

        with tempfile.TemporaryDirectory() as folder, patch.object(compare, "RESULTS", Path(folder)), \
                patch.object(compare.common, "api", answer), patch.object(compare.common, "spend"), \
                contextlib.redirect_stdout(io.StringIO()):
            def run(*options):
                with patch.object(sys, "argv", ["compare.py", *options]):
                    compare.main()
                return max(Path(folder).glob("*5-5.jsonl"))

            first = run("--tasks", "002-seed-tags", "--langs", "sugu", "--paired", "--trials", "2")
            pair, repeat = compare.lines(first)
            self.assertEqual(prompts[1], compare.LOOKUP + "\n\n" + prompts[2])
            self.assertEqual(pair["lookup"]["files"]["main.sg"], "lookup\n")
            self.assertEqual(pair["change"]["files"]["main.sg"], "ordinary\nordinary\n")
            self.assertNotIn("lookup", repeat)
            command = pair["build"]["commands"][0]
            self.assertEqual((command["reply"], command["source_changed"]), (1, True))

            # Interrupt the second block with a request still outstanding.
            first.write_text(json.dumps(pair) + "\n" + '{"task":')
            journal = first.with_suffix(".requests.jsonl")
            with journal.open("a") as file:
                file.write('{"reserved": 0.125}\n')
            prompts.clear()
            second = run("--resume", str(first))
            kept, retried = compare.lines(second)
            self.assertEqual(kept, pair)
            self.assertEqual(retried["trial"], 2)
            self.assertEqual(len(prompts), 2)
            carried = next(compare.lines(second.with_suffix(".requests.jsonl")))
            self.assertAlmostEqual(carried["cost"], 0.125 + 6 * 0.000003)
            self.assertGreater(compare.charged(second), carried["cost"])
            setup = second.with_suffix(".setup.json")
            info = json.loads(setup.read_text())
            info["inputs"] = {}
            setup.write_text(json.dumps(info))
            with self.assertRaisesRegex(ValueError, "inputs changed"):
                run("--resume", str(second))
