"""Reject incomplete or privileged permission evidence."""

import copy
import errno
import unittest

from observe_permissions import PROBE_UID, validate_probe
from run_pair import PairFailure


class PermissionEvidenceTests(unittest.TestCase):
    def evidence(self):
        return dict(uid=PROBE_UID, euid=PROBE_UID, gid=PROBE_UID, egid=PROBE_UID,
                    groups=[], effective_capabilities="0000000000000000",
                    attempts=[dict(name="1.zenoh", mode=mode, errno=errno.EACCES)
                              for mode in ("read", "read_write")])

    def test_complete_denial_is_accepted(self):
        validate_probe(self.evidence(), ["1.zenoh"])

    def test_privileged_or_incomplete_probe_is_rejected(self):
        original = self.evidence()
        for key, value in [("euid", 0), ("groups", [0]),
                           ("effective_capabilities", "0000000000000001"),
                           ("attempts", original["attempts"][:1]),
                           ("attempts", original["attempts"] * 2)]:
            data = copy.deepcopy(original)
            data[key] = value
            with self.subTest(key=key, value=value), self.assertRaises(PairFailure):
                validate_probe(data, ["1.zenoh"])

    def test_success_or_wrong_error_cannot_count_as_permission_denial(self):
        for error in (0, errno.ENOENT):
            data = self.evidence()
            data["attempts"][0]["errno"] = error
            with self.subTest(error=error), self.assertRaises(PairFailure):
                validate_probe(data, ["1.zenoh"])


if __name__ == "__main__":
    unittest.main()
