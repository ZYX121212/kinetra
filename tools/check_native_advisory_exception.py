#!/usr/bin/env python3
"""Enforce the scope and expiry of the native MuJoCo advisory exception."""

from __future__ import annotations

import argparse
import re
import sys
from datetime import date
from pathlib import Path


ADVISORY_ID = "RUSTSEC-2024-0436"
REMOVE_BY = date(2026, 12, 31)


def parse_date(value: str) -> date:
    try:
        return date.fromisoformat(value)
    except ValueError as error:
        raise argparse.ArgumentTypeError(
            f"expected ISO date YYYY-MM-DD, got {value!r}"
        ) from error


def fail(message: str) -> int:
    print(f"native advisory exception check failed: {message}", file=sys.stderr)
    return 1


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--as-of", type=parse_date, default=date.today())
    parser.add_argument(
        "--root", type=Path, default=Path(__file__).resolve().parent.parent
    )
    args = parser.parse_args()

    root_config = args.root / "deny.toml"
    native_config = args.root / "crates" / "kinetra-mujoco-worker" / "deny.toml"
    try:
        root_text = root_config.read_text(encoding="utf-8")
        native_text = native_config.read_text(encoding="utf-8")
    except OSError as error:
        return fail(str(error))

    if ADVISORY_ID in root_text:
        return fail(f"{ADVISORY_ID} must not appear in the portable root deny.toml")

    advisory_ids = sorted(set(re.findall(r"RUSTSEC-\d{4}-\d{4}", native_text)))
    if advisory_ids != [ADVISORY_ID]:
        return fail(
            "native deny.toml must contain exactly "
            f"{ADVISORY_ID}, found {advisory_ids or 'none'}"
        )

    if args.as_of >= REMOVE_BY:
        return fail(
            f"{ADVISORY_ID} exception expired on {REMOVE_BY.isoformat()} "
            f"(as-of {args.as_of.isoformat()})"
        )

    if f"2026-12-31" not in native_text:
        return fail("native deny.toml is missing the 2026-12-31 removal date")

    print(
        f"native advisory exception is scoped to {ADVISORY_ID} "
        f"and valid through {REMOVE_BY.isoformat()} (as-of {args.as_of.isoformat()})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

