import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))

import testenv  # noqa: E402
import broker as broker_module  # noqa: E402

LIVE = Path(r"C:\Work\DnaCalc\codex-runs\excel-service-v2")


class StateGuardTests(unittest.TestCase):
    """dc-wd7co: a test must never stop, start or signal a broker whose state is not under the test root."""

    def test_the_default_state_is_not_the_live_broker_in_tests(self):
        self.assertNotEqual(broker_module.DEFAULT_STATE, LIVE)
        root = Path(os.environ[testenv.ROOT_ENV]).resolve()
        self.assertTrue(broker_module.DEFAULT_STATE.resolve().is_relative_to(root))

    def test_the_default_desktop_and_endpoint_are_the_tests_own(self):
        from touchstone import client
        self.assertNotEqual(broker_module.default_desktop(), "DnaCalcExcelV2")
        root = Path(os.environ[testenv.ROOT_ENV]).resolve()
        self.assertTrue(client.default_endpoint().resolve().is_relative_to(root))

    def test_stop_refuses_a_state_outside_the_test_root(self):
        with self.assertRaises(broker_module.ForeignStateError):
            broker_module.command_stop(SimpleNamespace(state=LIVE))

    def test_start_ensure_and_heal_refuse_a_state_outside_the_test_root(self):
        for command in ("start", "ensure", "heal", "stop", "run"):
            with patch.object(sys, "argv", ["broker.py", command, "--state", str(LIVE)]), \
                 patch.object(broker_module, "launch_broker", create=True) as launch:
                with self.assertRaises(broker_module.ForeignStateError):
                    broker_module.main()
                launch.assert_not_called()

    def test_end_run_process_refuses_to_end_a_process_for_a_foreign_state(self):
        with patch.object(broker_module, "end_process_tree") as end:
            with self.assertRaises(broker_module.ForeignStateError):
                broker_module.end_run_process(LIVE, 0.1, pid=999999)
            end.assert_not_called()

    def test_a_broker_object_refuses_a_foreign_state(self):
        with self.assertRaises(broker_module.ForeignStateError):
            broker_module.Broker(SimpleNamespace(state=LIVE, admission=None))

    def test_a_state_under_the_test_root_is_accepted(self):
        with tempfile.TemporaryDirectory() as folder:
            broker_module.require_own_state(Path(folder))

    def test_without_a_test_root_any_state_is_accepted(self):
        with patch.dict(os.environ):
            os.environ.pop(testenv.ROOT_ENV)
            broker_module.require_own_state(LIVE)


if __name__ == "__main__":
    unittest.main()
