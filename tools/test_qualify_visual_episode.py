"""Behavioral checks for qualification failures, not a substitute for native proof."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import qualify_visual_episode as tool


class QualificationFailureTests(unittest.TestCase):
    def test_timeout_kills_only_the_owned_process_group_and_retains_logs(self):
        with tempfile.TemporaryDirectory() as root:
            directory = Path(root)
            records = []
            with self.assertRaisesRegex(tool.QualificationError, 'stage timeout'):
                tool.run_stage(directory, 'timeout', [sys.executable, '-c',
                    "import time; print('started', flush=True); time.sleep(20)"], 0.2, records)
            self.assertEqual(records[0]['exit_code'], -9)
            self.assertFalse(tool.group_exists(records[0]['process_group']))
            self.assertIn('started', (directory / 'timeout.stdout.log').read_text())

    def test_log_capacity_rejects_even_a_zero_exit_and_preserves_original_bytes(self):
        with tempfile.TemporaryDirectory() as root, patch.object(tool, 'MAX_LOG_BYTES', 1024):
            directory = Path(root)
            with self.assertRaisesRegex(tool.QualificationError, 'log capacity'):
                tool.run_stage(directory, 'large', [sys.executable, '-c',
                    "import sys; sys.stdout.buffer.write(b'x' * 2048)"], 5, [])
            self.assertEqual((directory / 'large.stdout.log').read_bytes(), b'x' * 2048)

    def test_nonzero_exit_never_becomes_a_successful_stage(self):
        with tempfile.TemporaryDirectory() as root:
            records = []
            with self.assertRaisesRegex(tool.QualificationError, 'nonzero exit 7'):
                tool.run_stage(Path(root), 'failure', [sys.executable, '-c',
                    "import sys; print('original failure', file=sys.stderr); sys.exit(7)"], 5, records)
            self.assertEqual(records[0]['exit_code'], 7)
            self.assertIn('original failure', (Path(root) / 'failure.stderr.log').read_text())

    def test_existing_log_and_recording_symlink_are_refused(self):
        with tempfile.TemporaryDirectory() as root:
            directory = Path(root)
            output = directory / 'old.stdout.log'
            output.write_text('keep original')
            with self.assertRaises(FileExistsError):
                tool.run_stage(directory, 'old', [sys.executable, '-c', 'pass'], 5, [])
            self.assertEqual(output.read_text(), 'keep original')
            (directory / 'alias').symlink_to(output)
            with self.assertRaisesRegex(tool.QualificationError, 'symbolic link'):
                tool.recording_inventory(directory)

    def test_semantic_failure_receipt_is_false_and_next_stage_is_not_started(self):
        with tempfile.TemporaryDirectory() as root:
            report_directory = Path(root) / 'new'
            arguments = tool.argparse.Namespace(report_directory=report_directory)
            with patch.object(tool, 'arguments', return_value=arguments), patch.object(
                tool, 'qualify', side_effect=tool.QualificationError('missing final acknowledgement')):
                self.assertEqual(tool.main(), 2)
            receipt = json.loads((report_directory / 'qualification.json').read_text())
            self.assertFalse(receipt['qualified'])
            self.assertEqual(receipt['stages'], [])
            self.assertIn('acknowledgement', receipt['error'])


if __name__ == '__main__':
    unittest.main()
