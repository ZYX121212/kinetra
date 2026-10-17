"""Bounded evidence collection and identity checks for the live observer."""

from pathlib import Path
import tempfile
import unittest

from observe_live_reader import bounded_log, identities, pressure_evidence
from run_pair import PairFailure


class LiveEvidenceTests(unittest.TestCase):
    def test_log_inspection_has_a_byte_cap(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "reader.log"
            path.write_text("reader_hold_started=true")
            self.assertIn("reader_hold_started", bounded_log(path))
            path.write_bytes(b"x" * 16385)
            with self.assertRaises(PairFailure):
                bounded_log(path)

    def test_pressure_requires_unique_complete_native_reports_and_fixed_bounds(self):
        valid = "pressure reader_held=true exhausted=true retained=2 max_alloc_us=7\npressure recovered=true safe_gc=true recovery_us=12\n"
        self.assertEqual(pressure_evidence(valid), dict(retained=2, max_alloc_us=7, recovery_us=12))
        for invalid in [valid.splitlines()[0], valid + valid, valid.replace("retained=2", "retained=8"),
                        valid.replace("retained=2", "retained=0"), valid.replace("max_alloc_us=7", "max_alloc_us=100001"),
                        valid.replace("recovery_us=12", "recovery_us=100001"), valid.replace("safe_gc=true", "safe_gc=false")]:
            with self.assertRaises(PairFailure):
                pressure_evidence(invalid)

    def test_same_name_with_new_inode_is_not_retained_identity(self):
        def state(inode):
            return dict(objects=[dict(name="1.zenoh", device=7, inode=inode)])
        self.assertEqual(identities(state(8)), identities(state(8)))
        self.assertFalse(identities(state(8)) & identities(state(9)))


if __name__ == "__main__":
    unittest.main()
