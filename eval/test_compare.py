"""Offline checks for the public comparison. Only the model and its ledger are replaced."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import compare


class Comparison(unittest.TestCase):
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
