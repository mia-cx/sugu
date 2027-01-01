"""Offline checks for the public comparison using real compilers and scripted replies."""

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
import versions


class Comparison(unittest.TestCase):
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

    def test_early_draft_changes_only_the_prompt_and_counts_backups_separately(self):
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
                patch.object(sys, "argv", ["compare.py", "--early-draft"]), contextlib.redirect_stdout(io.StringIO()):
            compare.main()
            path = next(Path(folder).glob("*5-5.jsonl"))
            first, second = compare.lines(path)
            setup = json.loads(path.with_suffix(".setup.json").read_text())
            control, early = [setup["prompts"][arm][name + " sugu"] for arm in early_draft.ARMS]
            self.assertEqual(prompts[1:], [control, early, early, control])
            self.assertEqual(early, control.replace("# Writing Sugu\n", "# Writing Sugu\n\n" + early_draft.SENTENCE + "\n"))
            self.assertNotIn(early_draft.SENTENCE, control)
            for record in (first, second):
                for run in record["attempts"].values():
                    self.assertEqual(run["files"]["main.sg"], "sugu-d4dd7f3\n")
                    self.assertEqual(early_draft.before_edit(run, False), (0, 0, False))
                    self.assertEqual(early_draft.before_edit(run, True), (1, 4, False))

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
