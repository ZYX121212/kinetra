#!/usr/bin/env python3
"""Exercise offline handoff recovery using real simulator fixture files."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PARAMETERS = ["1", "-1", "1", "1", "1", "0.001", "0", "100", "20"]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(argv, env=None):
    result = subprocess.run(argv, cwd=ROOT, env=env, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(f"qualification setup failed: {argv}\n{result.stdout}\n{result.stderr}")
    return result


def main():
    directory = Path(tempfile.mkdtemp(prefix="kinetra-handoff-command-"))
    fixtures = directory / "fixtures"
    run(["cargo", "build", "-p", "kinetra-agent", "--example", "episode_archive"])
    environment = os.environ.copy()
    environment["KINETRA_HANDOFF_FIXTURE_DIRECTORY"] = str(fixtures)
    run(["cargo", "test", "-p", "kinetra-worker", "--test", "joint_archive",
         "handoff_command_fixture_files_preserve_source_status_and_causal_evidence", "--", "--exact", "--nocapture"], environment)
    binary = ROOT / "target/debug/examples/episode_archive"
    inputs = {p: digest(p) for p in fixtures.iterdir()}
    cases = []
    for name, source, capture, parameters, success, protected in [
        ("exact", "original.stream", "capture.pb", PARAMETERS, True, None),
        ("short", "short.stream", "capture.pb", PARAMETERS, True, None),
        ("closed", "original.stream", "capture-closed.pb", PARAMETERS, True, None),
        ("torn", "torn.stream", "capture.pb", PARAMETERS, True, None),
        ("overrun", "overrun.stream", "capture.pb", PARAMETERS, False, None),
        ("sealed", "sealed.stream", "capture.pb", PARAMETERS, False, None),
        ("invalid-causality", "short.stream", "invalid-causality.pb", PARAMETERS, False, None),
        ("wrong-device", "original.stream", "capture.pb", ["2", *PARAMETERS[1:]], False, None),
        ("missing-timing", "original.stream", "capture.pb", PARAMETERS[:-1], False, None),
        ("existing-destination", "original.stream", "capture.pb", PARAMETERS, False, "destination"),
        ("existing-staging", "original.stream", "capture.pb", PARAMETERS, False, "staging"),
    ]:
        output = directory / f"{name}.pb"
        staging = Path(str(output) + ".pending")
        marker = b"previous content must survive"
        if protected:
            (output if protected == "destination" else staging).write_bytes(marker)
        result = subprocess.run([str(binary), "--recover-handoff", str(fixtures / source),
                                 str(fixtures / capture), str(output), *parameters],
                                cwd=ROOT, text=True, capture_output=True)
        assert (result.returncode == 0) == success, (name, result.returncode, result.stderr)
        if success:
            assert output.read_bytes() == (fixtures / capture).read_bytes(), name
            assert not staging.exists(), name
            assert "replay=Terminal" in result.stdout and "joint_verification=Some(Verified)" in result.stdout, name
            checked = run([str(binary), "--joint", str(output), *PARAMETERS])
            assert "JointRecordingHandoffFailed" in checked.stdout, name
            reason, boundary = ("Closed", 14) if name == "closed" else ("Full", 13)
            for text in (f"recording_handoff={reason} first_local_sequence={boundary}",
                         "report_time_nanos=50000000", "task_termination=Some(Failed"):
                assert text in result.stdout and text in checked.stdout, (name, text)
            assert "RecordingDegraded" in checked.stdout, name
        else:
            if protected == "destination":
                assert output.read_bytes() == marker, name
                # Publication preserves its synchronized staging for explicit recovery.
                assert staging.read_bytes() == (fixtures / capture).read_bytes(), name
            elif protected == "staging":
                assert not output.exists() and staging.read_bytes() == marker, name
            else:
                assert not output.exists() and not staging.exists(), name
        assert all(digest(p) == before for p, before in inputs.items()), name
        cases.append({"case": name, "exit_code": result.returncode, "stdout": result.stdout, "stderr": result.stderr})

    legacy = run([str(binary), "--joint", str(fixtures / "capture-unreported.pb"), *PARAMETERS])
    assert "recording_handoff=None" in legacy.stdout
    assert "report_time_nanos" not in legacy.stdout
    partial = run([str(binary), "--stream-joint", str(fixtures / "short.stream"), *PARAMETERS])
    assert "recording_handoff=None" in partial.stdout and "stream=Unfinished" in partial.stdout
    cases.extend([{"case": "legacy-unreported", "exit_code": legacy.returncode, "stdout": legacy.stdout},
                  {"case": "unfinished-inspection", "exit_code": partial.returncode, "stdout": partial.stdout}])
    assert all(digest(p) == before for p, before in inputs.items())
    report = directory / "qualification.json"
    report.write_text(json.dumps({"cases": cases, "source_hashes": {str(p): h for p, h in inputs.items()}}, indent=2))
    print(f"{len(cases)} command cases passed; inputs unchanged; report: {report}")


if __name__ == "__main__":
    main()
