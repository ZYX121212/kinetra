"""Behavioral tests using real, directly owned child processes."""

import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import run_pair


class PairTests(unittest.TestCase):
    def exercise(self, source, spawn_failure=False):
        children = []
        real_popen = subprocess.Popen

        def spawn(*args, **kwargs):
            if spawn_failure and children:
                raise OSError("injected publisher startup failure")
            child = real_popen(*args, **kwargs)
            children.append(child)
            return child

        with tempfile.TemporaryDirectory(prefix="kinetra-pair-test-") as directory:
            root = Path(directory)
            fixture = root / "fixture"
            fixture.write_text(f"#!{sys.executable}\n" + source)
            fixture.chmod(0o755)
            started = time.monotonic()
            with patch.object(run_pair.subprocess, "Popen", side_effect=spawn):
                try:
                    result = run_pair.run_pair(
                        fixture, "", "", root / "sub.log", root / "pub.log",
                        # Interpreter startup under concurrent Cargo/native work
                        # must fit before testing a deliberately stalled child.
                        timeout=5.0, startup_delay=0.1, cleanup_grace=0.3)
                except run_pair.PairFailure as error:
                    result = error
            self.assertLess(time.monotonic() - started, 8)
            for child in children:
                self.assertIsNotNone(child.returncode)
                # Popen must have waited, rather than merely sent a signal.
                with self.assertRaises(ChildProcessError):
                    os.waitpid(child.pid, os.WNOHANG)
            return result, children, (root / "sub.log").read_text()

    def test_normal_completion_and_nonzero_peer_status(self):
        result, children, _ = self.exercise(
            "import sys\nsys.exit(2 if sys.argv[1] == 'publisher' else 0)\n")
        self.assertEqual(result, (0, 2))
        self.assertEqual(len(children), 2)

    def test_signal_status_matches_shell_convention(self):
        result, _, _ = self.exercise(
            "import os, signal, sys\n"
            "if sys.argv[1] == 'publisher': os.kill(os.getpid(), signal.SIGTERM)\n")
        self.assertEqual(result, (0, 128 + signal.SIGTERM))
        self.assertEqual(run_pair.shell_status(-signal.SIGABRT), 134)

    def test_success_text_then_hung_subscriber_is_failure_and_reaped(self):
        result, children, log = self.exercise(
            "import signal, sys, time\n"
            "if sys.argv[1] == 'subscriber':\n"
            "    signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
            "    print('outcome=Borrowed', flush=True)\n"
            "    time.sleep(60)\n")
        self.assertIsInstance(result, run_pair.PairFailure)
        self.assertIn("deadline exceeded", str(result))
        self.assertIn("outcome=Borrowed", log)
        self.assertEqual(children[0].returncode, -signal.SIGKILL)

    def test_hung_publisher_is_failure_and_reaped(self):
        result, children, _ = self.exercise(
            "import signal, sys, time\n"
            "if sys.argv[1] == 'publisher':\n"
            "    signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
            "    time.sleep(60)\n")
        self.assertIsInstance(result, run_pair.PairFailure)
        self.assertEqual(children[1].returncode, -signal.SIGKILL)

    def test_second_spawn_failure_reaps_first_child(self):
        result, children, _ = self.exercise(
            "import time\ntime.sleep(60)\n", spawn_failure=True)
        self.assertIsInstance(result, run_pair.PairFailure)
        self.assertIn("publisher startup failure", str(result))
        self.assertEqual(len(children), 1)

    def test_invalid_budgets_spawn_nothing(self):
        for timeout in (0, -1, float('inf'), float('nan')):
            with self.subTest(timeout=timeout), \
                    patch.object(run_pair.subprocess, "Popen") as spawn:
                with self.assertRaises(run_pair.PairFailure):
                    run_pair.run_pair("unused", "", "", "unused", "unused",
                                      timeout=timeout)
                spawn.assert_not_called()

    def test_partial_credentials_spawn_nothing(self):
        for credentials in (dict(subscriber_user=65534), dict(subscriber_group=65534),
                            dict(publisher_user=65534), dict(publisher_group=65534)):
            with self.subTest(credentials=credentials), \
                    patch.object(run_pair.subprocess, "Popen") as spawn:
                with self.assertRaises(run_pair.PairFailure):
                    run_pair.run_pair("unused", "", "", "unused", "unused", **credentials)
                spawn.assert_not_called()

    def test_credentials_apply_only_to_subscriber_and_clear_groups(self):
        with tempfile.TemporaryDirectory() as directory, \
                patch.object(run_pair.subprocess, "Popen") as spawn:
            spawn.return_value.poll.return_value = 0
            spawn.return_value.returncode = 0
            root = Path(directory)
            self.assertEqual(run_pair.run_pair(
                "unused", "", "", root / "sub", root / "pub", startup_delay=0,
                subscriber_user=65534, subscriber_group=65534), (0, 0))
            subscriber, publisher = spawn.call_args_list
            self.assertEqual(subscriber.kwargs["user"], 65534)
            self.assertEqual(subscriber.kwargs["group"], 65534)
            self.assertEqual(subscriber.kwargs["extra_groups"], [])
            self.assertFalse({"user", "group", "extra_groups"} & publisher.kwargs.keys())

    def test_credentials_apply_only_to_publisher_and_clear_groups(self):
        with tempfile.TemporaryDirectory() as directory, \
                patch.object(run_pair.subprocess, "Popen") as spawn:
            spawn.return_value.poll.return_value = 0
            spawn.return_value.returncode = 0
            root = Path(directory)
            self.assertEqual(run_pair.run_pair(
                "unused", "", "", root / "sub", root / "pub", startup_delay=0,
                publisher_user=65534, publisher_group=65534), (0, 0))
            subscriber, publisher = spawn.call_args_list
            self.assertFalse({"user", "group", "extra_groups"} & subscriber.kwargs.keys())
            self.assertEqual(publisher.kwargs["user"], 65534)
            self.assertEqual(publisher.kwargs["group"], 65534)
            self.assertEqual(publisher.kwargs["extra_groups"], [])

    def test_each_peer_retains_its_own_credentials(self):
        with tempfile.TemporaryDirectory() as directory, \
                patch.object(run_pair.subprocess, "Popen") as spawn:
            spawn.return_value.poll.return_value = 0
            spawn.return_value.returncode = 0
            root = Path(directory)
            self.assertEqual(run_pair.run_pair(
                "unused", "", "", root / "sub", root / "pub", startup_delay=0,
                subscriber_user=65533, subscriber_group=65533,
                publisher_user=65534, publisher_group=65534), (0, 0))
            subscriber, publisher = spawn.call_args_list
            self.assertEqual((subscriber.kwargs["user"], subscriber.kwargs["group"]),
                             (65533, 65533))
            self.assertEqual((publisher.kwargs["user"], publisher.kwargs["group"]),
                             (65534, 65534))
            self.assertEqual(subscriber.kwargs["extra_groups"], [])
            self.assertEqual(publisher.kwargs["extra_groups"], [])

    def test_runner_termination_cleans_up_both_owned_children(self):
        with tempfile.TemporaryDirectory(prefix="kinetra-pair-signal-") as directory:
            root = Path(directory)
            fixture = root / "fixture"
            fixture.write_text(
                f"#!{sys.executable}\nimport os, signal, time\n"
                "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
                "print(os.getpid(), flush=True)\ntime.sleep(60)\n")
            fixture.chmod(0o755)
            logs = [root / "sub.log", root / "pub.log"]
            runner = subprocess.Popen(
                [sys.executable, str(Path(run_pair.__file__)), "--", str(fixture),
                 *map(str, logs), "", ""], stdout=subprocess.PIPE,
                stderr=subprocess.PIPE, text=True)
            try:
                ready_deadline = time.monotonic() + 4
                while not all(path.exists() and path.stat().st_size for path in logs):
                    if time.monotonic() >= ready_deadline:
                        self.fail("owned fixtures did not start")
                    time.sleep(0.02)
                pids = [int(path.read_text().strip()) for path in logs]
                runner.terminate()
                stdout, stderr = runner.communicate(timeout=4)
                self.assertNotEqual(runner.returncode, 0)
                self.assertEqual(stdout, "")
                self.assertIn("pair interrupted", stderr)
                for pid in pids:
                    with self.assertRaises(ProcessLookupError):
                        os.kill(pid, 0)
            finally:
                if runner.poll() is None:
                    runner.terminate()
                    runner.communicate(timeout=4)


if __name__ == "__main__":
    unittest.main()
