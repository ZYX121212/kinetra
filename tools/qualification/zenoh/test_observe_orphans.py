"""Tests for conservative, bounded observation of fixture-owned SHM objects."""

from pathlib import Path
import tempfile
import signal
import subprocess
import sys
import unittest
from unittest.mock import patch

import observe_orphans
from observe_orphans import require_empty, run_cleanup, snapshot
from run_pair import PairFailure


class OrphanObservationTests(unittest.TestCase):
    def cleanup_fixture(self, source, timeout=5):
        children = []
        real_popen = subprocess.Popen

        def spawn(*args, **kwargs):
            child = real_popen(*args, **kwargs)
            children.append(child)
            return child

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            binary = root / "cleanup-fixture"
            binary.write_text(f"#!{sys.executable}\n" + source)
            binary.chmod(0o755)
            with patch.object(observe_orphans.subprocess, "Popen", side_effect=spawn):
                try:
                    run_cleanup(binary, root / "scan.log", timeout=timeout, grace=0.3)
                    result = None
                except PairFailure as error:
                    result = error
            self.assertEqual(len(children), 1)
            self.assertIsNotNone(children[0].returncode)
            with self.assertRaises(ChildProcessError):
                import os
                os.waitpid(children[0].pid, os.WNOHANG)
            return result, children[0].returncode

    def test_cleanup_scan_requires_status_and_marker(self):
        result, status = self.cleanup_fixture("print('cleanup scan_returned=true')\n")
        self.assertIsNone(result)
        self.assertEqual(status, 0)
        result, _ = self.cleanup_fixture(
            "import sys\nprint('cleanup scan_returned=true')\nsys.exit(2)\n")
        self.assertIn("exit status=2", str(result))
        result, _ = self.cleanup_fixture("print('no completion evidence')\n")
        self.assertIn("marker missing", str(result))

    def test_hung_cleanup_scan_is_killed_reaped_and_failed(self):
        result, status = self.cleanup_fixture(
            "import signal, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
            "print('cleanup scan_returned=true', flush=True)\ntime.sleep(60)\n")
        self.assertIn("deadline exceeded", str(result))
        self.assertEqual(status, -signal.SIGKILL)

    def test_snapshot_preserves_identity_size_and_mode(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "123.zenoh"
            path.write_bytes(b"fixture")
            path.chmod(0o600)
            result = snapshot(directory)
            item = result["objects"][0]
            self.assertEqual(item["inode"], path.stat().st_ino)
            self.assertEqual(item["device"], path.stat().st_dev)
            self.assertEqual(item["bytes"], 7)
            self.assertEqual(item["mode"], "0o600")
            with self.assertRaises(PairFailure):
                require_empty(result, "baseline")

    def test_empty_namespace_and_unrelated_entries(self):
        with tempfile.TemporaryDirectory() as directory:
            require_empty(snapshot(directory), "baseline")
            (Path(directory) / "other-service").touch()
            with self.assertRaises(PairFailure):
                snapshot(directory)

    def test_entry_budget_rejects_unbounded_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            for index in range(129):
                (Path(directory) / f"{index}.zenoh").touch()
            with self.assertRaises(PairFailure):
                snapshot(directory)


if __name__ == "__main__":
    unittest.main()
