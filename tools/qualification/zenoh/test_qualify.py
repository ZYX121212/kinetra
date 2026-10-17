"""Regression tests for process-status validation in the candidate matrix."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class QualificationStatusTests(unittest.TestCase):
    def run_matrix(self, subscriber_status, publisher_status, prebuilt=False):
        with tempfile.TemporaryDirectory(prefix="kinetra-zenoh-status-test-") as directory:
            root = Path(directory)
            (root / "target/debug").mkdir(parents=True)
            (root / "commands").mkdir()
            script = root / "qualify.sh"
            script.write_text(Path(__file__).with_name("qualify.sh").read_text())
            (root / "run_pair.py").write_text(
                Path(__file__).with_name("run_pair.py").read_text())
            cargo = root / "commands/cargo"
            cargo.write_text("#!/bin/sh\nexit 0\n")
            cargo.chmod(0o755)
            fixture = root / "target/debug/kinetra-zenoh-qualification"
            fixture.write_text(
                '#!/bin/sh\nprintf "%s\\n" "outcome=Borrowed"\n'
                f'if [ "$1" = subscriber ]; then exit {subscriber_status}; fi\n'
                f"exit {publisher_status}\n"
            )
            fixture.chmod(0o755)
            environment = os.environ.copy()
            environment["PATH"] = str(root / "commands") + os.pathsep + environment["PATH"]
            command = ["sh", str(script)]
            if prebuilt:
                command.extend(["--prebuilt-binary", str(fixture)])
                # A runtime-only run must never invoke Cargo.
                cargo.write_text("#!/bin/sh\nexit 99\n")
            return subprocess.run(
                command,
                capture_output=True,
                text=True,
                env=environment,
                timeout=10,
                check=False,
            )

    def test_success_text_cannot_hide_subscriber_failure(self):
        result = self.run_matrix(2, 0)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("subscriber_status=2 expected_subscriber_status=0", result.stdout)
        self.assertNotIn("PASS case=shm_borrowed", result.stdout)
        self.assertNotIn("qualification matrix PASS", result.stdout)

    def test_success_text_cannot_hide_publisher_failure(self):
        result = self.run_matrix(0, 2)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("publisher_status=2 expected_publisher_status=0", result.stdout)
        self.assertNotIn("PASS case=shm_borrowed", result.stdout)
        self.assertNotIn("qualification matrix PASS", result.stdout)

    def test_prebuilt_mode_keeps_status_gate_without_invoking_cargo(self):
        result = self.run_matrix(0, 2, prebuilt=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("using prebuilt Zenoh qualification fixture", result.stdout)
        self.assertIn("publisher_status=2 expected_publisher_status=0", result.stdout)
        self.assertNotIn("building Zenoh qualification fixture", result.stdout)
        self.assertNotIn("qualification matrix PASS", result.stdout)

    def test_prebuilt_mode_requires_an_executable(self):
        result = subprocess.run(
            ["sh", str(Path(__file__).with_name("qualify.sh")),
             "--prebuilt-binary", "/nonexistent/kinetra-qualified-binary"],
            capture_output=True, text=True, timeout=5, check=False)
        self.assertEqual(result.returncode, 2)
        self.assertIn("usage:", result.stderr)
        self.assertNotIn("qualification matrix PASS", result.stdout)


if __name__ == "__main__":
    unittest.main()
