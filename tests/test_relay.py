"""Offline recovery tests. No Docker or camera connection."""
from pathlib import Path
import runpy
import unittest
from unittest.mock import Mock, patch

main = runpy.run_path(str(Path(__file__).with_name("relay-check.py")))["main"]
IMAGE = "sha256:" + "a" * 64
STREAMS = {"a_local", "a_enhanced", "b_local", "b_enhanced"}


class RelayCheck(unittest.TestCase):
    def test_failed_trial_checks_all_feeds_then_stops(self):
        trial = Mock(side_effect=TimeoutError)
        decode = Mock()
        with patch.dict(main.__globals__, inventory=lambda _: STREAMS,
                        trial=trial, decode=decode):
            with self.assertRaises(TimeoutError):
                main("1234", "5678", IMAGE)
        self.assertEqual(trial.call_count, 1)
        self.assertEqual(decode.call_count, len(STREAMS))

    def test_drift_blocks_next_trial(self):
        trial = Mock()
        inventory = Mock(side_effect=[STREAMS, {"a_local"}])
        with patch.dict(main.__globals__, inventory=inventory, trial=trial):
            with self.assertRaisesRegex(RuntimeError, "inventory changed"):
                main("1234", "5678", IMAGE)
        self.assertEqual(trial.call_count, 1)

    def test_rejects_tag(self):
        trial = Mock()
        with patch.dict(main.__globals__, inventory=lambda _: STREAMS, trial=trial):
            with self.assertRaises(RuntimeError):
                main("1234", "5678", "latest")
        trial.assert_not_called()
