#!/usr/bin/env python3
"""Verify declared Kinetra dependency boundaries against Cargo metadata."""

from __future__ import annotations

import json
from pathlib import Path
import subprocess
import sys


REPOSITORY = Path(__file__).resolve().parent.parent
NATIVE_MANIFEST = REPOSITORY / "crates/kinetra-mujoco-worker/Cargo.toml"


def cargo_metadata(manifest: Path | None = None) -> dict[str, object]:
    command = ["cargo", "metadata", "--format-version", "1", "--no-deps"]
    if manifest is not None:
        command.extend(["--manifest-path", str(manifest)])
    result = subprocess.run(
        command,
        check=True,
        capture_output=True,
        text=True,
        cwd=REPOSITORY,
    )
    return json.loads(result.stdout)


def main() -> int:
    root_metadata = cargo_metadata()
    native_metadata = cargo_metadata(NATIVE_MANIFEST)
    packages = [*root_metadata["packages"], *native_metadata["packages"]]
    kinetra_names = {package["name"] for package in packages if package["name"].startswith("kinetra-")}
    failures: list[str] = []

    native_name = "kinetra-mujoco-worker"
    native_packages = [package for package in native_metadata["packages"] if package["name"] == native_name]
    if any(package["name"] == native_name for package in root_metadata["packages"]):
        failures.append(f"{native_name}: native package must be excluded from the root workspace")
    if len(native_packages) != 1:
        failures.append(f"{native_name}: native workspace must contain exactly one native package")
    else:
        target_kinds = {kind for target in native_packages[0]["targets"] for kind in target["kind"]}
        forbidden_library_kinds = {
            "lib",
            "rlib",
            "dylib",
            "cdylib",
            "staticlib",
            "proc-macro",
        }
        if "bin" not in target_kinds or target_kinds & forbidden_library_kinds:
            failures.append(
                f"{native_name}: expected a binary and no library target, "
                f"got {sorted(target_kinds)}"
            )

    for package in packages:
        name = package["name"]
        if name not in kinetra_names:
            continue
        metadata = package.get("metadata", {}).get("kinetra")
        if not isinstance(metadata, dict):
            failures.append(f"{name}: missing package.metadata.kinetra")
            continue

        allowed = set(metadata.get("allowed-kinetra-dependencies", []))
        allowed_test = set(metadata.get("allowed-test-kinetra-dependencies", []))
        normal: set[str] = set()
        test_only: set[str] = set()
        for dependency in package["dependencies"]:
            dependency_name = dependency.get("rename") or dependency["name"]
            if dependency_name not in kinetra_names:
                continue
            kind = dependency.get("kind")
            if kind is None or kind == "normal":
                normal.add(dependency_name)
            if kind == "dev":
                test_only.add(dependency_name)

        if name == "kinetra-openai" and (
            metadata.get("layer") != "model-adapter"
            or allowed != {"kinetra-core", "kinetra-protocol", "kinetra-agent"}
        ):
            failures.append(f"{name}: OpenAI model adapter must depend inward on core/protocol/agent only")
        if "kinetra-openai" in normal and name != "kinetra-supervisor":
            failures.append(f"{name}: only the approved supervisor may compose OpenAI")
        if name == "kinetra-hardware" and (
            metadata.get("layer") != "hardware-adapter" or allowed != {"kinetra-core"}
        ):
            failures.append(f"{name}: hardware adapter may depend inward on core only")
        if name in {"kinetra-core", "kinetra-runtime", "kinetra-sim", "kinetra-agent", "kinetra-onnx"} and "kinetra-hardware" in normal:
            failures.append(f"{name}: must not depend on a physical hardware adapter")

        if normal != allowed:
            failures.append(
                f"{name}: normal dependencies {sorted(normal)} != metadata {sorted(allowed)}"
            )
        if test_only != allowed_test:
            failures.append(
                f"{name}: test dependencies {sorted(test_only)} != metadata {sorted(allowed_test)}"
            )
        if name in allowed or name in allowed_test:
            failures.append(f"{name}: self-dependency is not allowed")
        unknown = (allowed | allowed_test) - kinetra_names
        if unknown:
            failures.append(f"{name}: unknown Kinetra dependencies {sorted(unknown)}")

    if failures:
        print("architecture metadata check failed:", file=sys.stderr)
        for failure in failures:
            print(f"- {failure}", file=sys.stderr)
        return 1
    print(
        f"architecture metadata check passed for {len(kinetra_names)} crates "
        "across the portable and excluded native workspaces"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
