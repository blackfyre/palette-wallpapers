#!/usr/bin/env python3
"""Workspace policy gate (handover §5, G8; establish-rust-workspace spec).

Fails when a workspace package:
- does not inherit the workspace lints (`[lints] workspace = true`), so
  `unsafe_code = "forbid"` would not apply to it; or
- does not declare `license = "MIT"` exactly. deny.toml admits MPL-2.0 for
  third-party crates only; this check keeps it out of workspace packages.

Usage: check-workspace-policy.py [path/to/Cargo.toml]
"""

import json
import subprocess
import sys
import tomllib


def main() -> int:
    command = ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
    if len(sys.argv) > 1:
        command += ["--manifest-path", sys.argv[1]]
    # check=True: a cargo metadata failure fails the gate instead of passing it.
    metadata = json.loads(subprocess.run(command, check=True, capture_output=True, text=True).stdout)
    members = set(metadata["workspace_members"])
    packages = [package for package in metadata["packages"] if package["id"] in members]
    if not packages:
        print("::error::cargo metadata listed no workspace packages")
        return 1
    failures = []
    for package in packages:
        name = package["name"]
        if package.get("license") != "MIT":
            failures.append(f"{name}: license is {package.get('license')!r}, expected 'MIT'")
        with open(package["manifest_path"], "rb") as manifest:
            lints = tomllib.load(manifest).get("lints")
        if not (isinstance(lints, dict) and lints.get("workspace") is True):
            failures.append(f"{name}: missing [lints] workspace = true")
    for failure in failures:
        print(f"::error::{failure}")
    if not failures:
        print(f"workspace policy ok: {len(packages)} package(s)")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
