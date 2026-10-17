"""Cross-UID delivery must not pass on success text or observation completion alone."""

import unittest
from pathlib import Path
import tempfile
from unittest.mock import patch

import observe_cross_uid
from observe_cross_uid import delivery_succeeded, safety_case_succeeded


class DeliveryTests(unittest.TestCase):
    def test_native_transport_reports_cannot_be_inferred_or_ambiguous(self):
        report = "native_transport role=subscriber negotiated_shm="
        self.assertTrue(observe_cross_uid.reported_transport_state(report + "true", "subscriber"))
        self.assertFalse(observe_cross_uid.reported_transport_state(report + "false", "subscriber"))
        for invalid in ("", "configured_shm=true", report + "unknown",
                        report + "true\n" + report + "true",
                        report + "true\n" + report + "false"):
            with self.subTest(invalid=invalid), self.assertRaises(observe_cross_uid.PairFailure):
                observe_cross_uid.reported_transport_state(invalid, "subscriber")
        with self.assertRaises(observe_cross_uid.PairFailure):
            observe_cross_uid.reported_transport_state(report + "true", "publisher")

    def test_both_credential_directions_retain_failed_peer_status(self):
        calls = []

        def pair(binary, sub_flags, pub_flags, sub, pub, **credentials):
            calls.append(credentials)
            sub.write_text("native_transport role=subscriber negotiated_shm=false\n"
                           "is_shm=false bytes_match=true outcome=Copied")
            pub.write_text("native_transport role=publisher negotiated_shm=true\n")
            return (1, 0) if credentials["publisher_user"] == 0 else (0, 0)

        with tempfile.TemporaryDirectory() as directory, \
                patch.object(observe_cross_uid, "CREDENTIAL_DIRECTIONS",
                             (("root_publisher", 0, 65534), ("root_subscriber", 65534, 0))), \
                patch.object(observe_cross_uid, "run_pair", side_effect=pair), \
                patch.object(observe_cross_uid, "run_cleanup") as cleanup, \
                patch.object(observe_cross_uid, "snapshot", return_value={"objects": []}):
            evidence = observe_cross_uid.observe_credential_directions("unused", Path(directory))
            self.assertFalse(evidence["delivery_passed"])
            self.assertFalse(evidence["cases"][0]["delivery_succeeded"])
            self.assertTrue(evidence["cases"][1]["delivery_succeeded"])
            self.assertEqual(calls, [
                dict(publisher_user=0, publisher_group=0, subscriber_user=65534, subscriber_group=65534),
                dict(publisher_user=65534, publisher_group=65534, subscriber_user=0, subscriber_group=0)])
            self.assertEqual(cleanup.call_count, 2)
            self.assertTrue((Path(directory) / "observations.json").is_file())

    def exercise_subscriber_cleanup(self, residual_after_scan):
        scenario = ("reader_abort", "--abort", "", (134, 0),
                    ("is_shm=false bytes_match=true outcome=Copied",))
        residual = {"objects": [{"name": "1.zenoh", "uid": 65534}]}

        def pair(binary, sub_flags, pub_flags, sub, pub, **credentials):
            sub.write_text(scenario[-1][0])
            return (134, 0)

        with tempfile.TemporaryDirectory() as directory, \
                patch.object(observe_cross_uid, "COPY_SAFETY_CASES", (scenario,)), \
                patch.object(observe_cross_uid, "run_pair", side_effect=pair), \
                patch.object(observe_cross_uid, "run_cleanup") as cleanup, \
                patch.object(observe_cross_uid, "snapshot", side_effect=[
                    {"objects": []}, residual, residual if residual_after_scan else {"objects": []}]):
            if residual_after_scan:
                with self.assertRaises(observe_cross_uid.PairFailure):
                    observe_cross_uid.observe_copy_safety("unused", Path(directory), True)
            else:
                evidence = observe_cross_uid.observe_copy_safety("unused", Path(directory), True)
                self.assertTrue(evidence["checks_passed"])
                self.assertEqual(evidence["cleanup_uid"], 65534)
                self.assertTrue(evidence["cases"][0]["subscriber_cleanup_empty"])
                self.assertNotIn("root_cleanup_empty", evidence["cases"][0])
            cleanup.assert_called_once()
            self.assertEqual(cleanup.call_args.kwargs, dict(user=65534, group=65534))
            self.assertTrue((Path(directory) / "observations.json").is_file())

    def test_subscriber_cleanup_uses_own_uid_without_root_fallback(self):
        self.exercise_subscriber_cleanup(False)

    def test_scan_return_without_reclamation_remains_failure(self):
        self.exercise_subscriber_cleanup(True)

    def test_rejection_requires_stage_markers_and_cannot_accept_success(self):
        markers = ("validation_rejected=Expired", "payload_inspected=false reader_retained=false")
        text = " ".join(markers)
        self.assertTrue(safety_case_succeeded((0, 0), (0, 0), text, markers))
        for invalid in (markers[0], text + " outcome=Copied", text + " outcome=Borrowed"):
            self.assertFalse(safety_case_succeeded((0, 0), (0, 0), invalid, markers))
        self.assertFalse(safety_case_succeeded((1, 0), (0, 0), text, markers))

    def test_expected_abort_is_exact_and_still_requires_copy_receipt(self):
        markers = ("is_shm=false bytes_match=true outcome=Copied",)
        self.assertTrue(safety_case_succeeded((0, 134), (0, 134), markers[0], markers))
        self.assertFalse(safety_case_succeeded((0, 0), (0, 134), markers[0], markers))
        self.assertFalse(safety_case_succeeded((0, 134), (0, 134), "", markers))

    def test_receipt_cannot_override_either_failed_process(self):
        for statuses in ((1, 0), (0, 1), (134, 0)):
            self.assertFalse(delivery_succeeded(statuses, True, False))

    def test_success_requires_unambiguous_receipt(self):
        self.assertFalse(delivery_succeeded((0, 0), False, False))
        self.assertFalse(delivery_succeeded((0, 0), True, True))
        self.assertTrue(delivery_succeeded((0, 0), True, False))
        self.assertTrue(delivery_succeeded((0, 0), False, True))

    def test_mixed_modes_are_forwarded_and_failed_baseline_is_retained(self):
        calls = []

        def pair(binary, sub_flags, pub_flags, sub, pub, **credentials):
            calls.append((sub_flags, pub_flags, credentials))
            sub.write_text("is_shm=false bytes_match=true outcome=Copied")
            pub.write_text("")
            return (1, 0) if not sub_flags and not pub_flags else (0, 0)

        with tempfile.TemporaryDirectory() as directory, \
                patch.object(observe_cross_uid, "run_pair", side_effect=pair), \
                patch.object(observe_cross_uid, "run_cleanup") as cleanup, \
                patch.object(observe_cross_uid, "snapshot", return_value={"objects": []}):
            evidence = observe_cross_uid.observe("unused", Path(directory))
            self.assertFalse(evidence["delivery_passed"])
            self.assertFalse(evidence["cases"][0]["delivery_succeeded"])
            self.assertEqual([item[:2] for item in calls],
                             [("", ""), ("--copy", ""), ("", "--copy"), ("--copy", "--copy")])
            self.assertTrue(all(item[2] == dict(subscriber_user=65534, subscriber_group=65534)
                                for item in calls))
            self.assertEqual(cleanup.call_count, 4)
            self.assertTrue((Path(directory) / "observations.json").is_file())


if __name__ == "__main__":
    unittest.main()
