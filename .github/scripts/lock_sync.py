#!/usr/bin/env python3
"""Keep the lock files releasable where Dependabot cannot: run by lock-sync.yml.

Two gaps Dependabot leaves, both seen on 2026-12-07:

* Security advisories it does not know about. `cargo audit` reads the RustSec
  database, Dependabot the GitHub advisory database; serde_json and url had a
  RustSec advisory and no Dependabot pull request. Every Rust pull request then
  fails its audit, including the ones that carry an unrelated fix.
* The Tauri family. Dependabot moves @tauri-apps/api to the next minor in the
  npm group, but on the Rust side it updates crate by crate, while tauri,
  tauri-utils, tauri-runtime and the plugins only move together. The npm side
  then gets merged, and no release can be built (tauri_versions.py).

What this does, in the working tree only (the workflow commits and pushes):

1. For every advisory `cargo audit` reports, `cargo update -p <crate>@<version>`:
   the newest version the existing requirements allow. A fix that needs a new
   major, or that a dependency pins, stays reported.
2. When the npm and Rust sides of Tauri differ in major.minor, the side that is
   behind is updated: every tauri* crate in one `cargo update`, or the
   @tauri-apps packages with `npm update --package-lock-only`.

`--tauri-only` skips step 1; dependabot-auto-merge.yml uses it on a scratch
checkout to ask whether the Rust side can follow an npm pull request at all.

Outputs (GITHUB_OUTPUT): changed, security, problems (true/false). The commit
message goes to $LOCK_SYNC_MESSAGE, what could not be fixed to $LOCK_SYNC_PROBLEMS.
"""

import json
import os
import subprocess
import sys

from tauri_versions import (CARGO_LOCK, PACKAGE_LOCK, crate_versions, describe, minor,
                            newest, npm_versions, read_mismatches, version_key)

CARGO_DIR = "tauri/src-tauri"
NPM_DIR = "tauri"


def run(cmd: list[str], cwd: str, check: bool = True) -> subprocess.CompletedProcess:
    print(f"$ {' '.join(cmd)}  (in {cwd})", flush=True)
    result = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if result.stderr.strip():
        print(result.stderr.rstrip())
    if check and result.returncode != 0:
        raise SystemExit(f"::error::{' '.join(cmd)} failed with exit code {result.returncode}")
    return result


def emit(**values: str) -> None:
    for key, value in values.items():
        print(f"{key}={value}")
    path = os.environ.get("GITHUB_OUTPUT")
    if path:
        with open(path, "a", encoding="utf-8") as handle:
            for key, value in values.items():
                handle.write(f"{key}={value}\n")


def read(path: str) -> str:
    with open(path, encoding="utf-8") as handle:
        return handle.read()


def audit() -> list[dict]:
    """Vulnerabilities `cargo audit` reports, after the ignores in .cargo/audit.toml."""
    # Exit code 1 means "vulnerabilities found", which is the case we handle;
    # anything the JSON cannot describe is a real failure.
    result = run(["cargo", "audit", "--json", "--quiet"], CARGO_DIR, check=False)
    try:
        report = json.loads(result.stdout)
    except json.JSONDecodeError:
        raise SystemExit(f"::error::cargo audit gave no JSON report (exit code {result.returncode})")
    return report["vulnerabilities"]["list"]


def compatible(old: str, new: str) -> bool:
    """Would Cargo treat `new` as a semver-compatible update of `old`?"""
    a, b = version_key(old), version_key(new)
    return a[:1] == b[:1] if a[0] > 0 else a[:2] == b[:2]


def fix_advisories() -> tuple[list[dict], list[str]]:
    """Update every crate with an advisory as far as its requirements allow.

    Returns the moves that fixed their advisory (these make the pull request a
    security update), and what is still reported afterwards. A crate that moved
    but is still affected (the fix needs a new major) is in neither list as a
    fix: it shows up as a problem, and the move rides along as a plain update.
    """
    found = audit()
    if not found:
        print("cargo audit: no advisories.")
        return [], []

    for vuln in found:
        advisory = vuln["advisory"]
        package = vuln["package"]
        print(f"{advisory['id']}: {package['name']} {package['version']} "
              f"(patched: {', '.join(vuln['versions']['patched']) or 'none'})")

    before = crate_versions(read(CARGO_LOCK))
    targets = sorted({f"{v['package']['name']}@{v['package']['version']}" for v in found})
    for target in targets:
        # One crate at a time: a crate that cannot move (pinned by a dependency)
        # must not stop the others. `cargo update` then leaves the lock as it was.
        run(["cargo", "update", "-p", target], CARGO_DIR, check=False)
    after = crate_versions(read(CARGO_LOCK))

    left = audit()
    still = {(v["package"]["name"], v["package"]["version"]) for v in left}
    updated = []
    for target in targets:
        name, old = target.split("@", 1)
        if old in after.get(name, []):
            continue  # did not move
        # A crate can be in the lock twice (e.g. rustls-webpki 0.102 and 0.103);
        # the new version of this copy is the one in the same semver range.
        new = [v for v in set(after.get(name, [])) - set(before.get(name, [])) if compatible(old, v)]
        if len(new) != 1 or (name, new[0]) in still:
            continue
        ids = sorted({v["advisory"]["id"] for v in found
                      if v["package"]["name"] == name and v["package"]["version"] == old})
        updated.append({"name": name, "old": old, "new": new[0], "ids": ids})

    problems = [
        f"{v['advisory']['id']}: {v['package']['name']} {v['package']['version']} "
        f"(patched: {', '.join(v['versions']['patched']) or 'none'}) — {v['advisory']['title']}"
        for v in left
    ]
    return updated, problems


def align_tauri() -> tuple[list[str], list[str]]:
    """Bring the side of Tauri that is behind up to the other side's major.minor."""
    pairs = read_mismatches()
    if not pairs:
        print("Tauri: npm and Rust agree.")
        return [], []

    for pair in pairs:
        print(f"Tauri mismatch: {describe(pair)}")

    def key(version: str) -> tuple[int, ...]:
        return version_key(minor(version))

    changes, problems = [], []

    if any(key(p["crate_version"]) < key(p["npm_version"]) for p in pairs):
        # The whole family in one command: tauri-utils is pinned by the tauri
        # crate and the plugins, so updating `tauri` alone changes nothing.
        crates = crate_versions(read(CARGO_LOCK))
        old = newest(crates.get("tauri", ["0"]))
        args = ["cargo", "update"]
        for name, versions in sorted(crates.items()):
            if name.startswith("tauri"):
                for version in versions:
                    args += ["-p", f"{name}@{version}"]
        if run(args, CARGO_DIR, check=False).returncode != 0:
            problems.append("cargo update of the tauri crates failed (see the log)")
        new = newest(crate_versions(read(CARGO_LOCK)).get("tauri", ["0"]))
        if new != old:
            changes.append(f"the tauri crates to {minor(new)} (tauri {old} → {new})")

    # Read again: the Rust update goes to the newest 2.x and can overshoot npm.
    pairs = read_mismatches()
    if any(key(p["npm_version"]) < key(p["crate_version"]) for p in pairs):
        npm = npm_versions(read(PACKAGE_LOCK))
        old = npm.get("api", "")
        # Only the packages that have a Rust counterpart, plus the CLI that builds
        # them; npm brings the CLI's platform packages along by itself.
        packages = sorted(f"@tauri-apps/{name}" for name in npm
                          if name in ("api", "cli") or name.startswith("plugin-"))
        cmd = ["npm", "update", "--package-lock-only", "--ignore-scripts", *packages]
        if run(cmd, NPM_DIR, check=False).returncode != 0:
            problems.append("npm update of the @tauri-apps packages failed (see the log)")
        new = npm_versions(read(PACKAGE_LOCK)).get("api", "")
        if new != old:
            changes.append(f"@tauri-apps to {minor(new)} (@tauri-apps/api {old} → {new})")

    problems += [f"Tauri still mismatched: {describe(p)}" for p in read_mismatches()]
    return changes, problems


def message(updated: list[dict], tauri: list[str]) -> str:
    """Commit message in Dependabot's shape, so dep-release reads it the same way.

    prepare-dep-release.py turns the subject into the CHANGELOG bullet, and treats
    an `updated-dependencies:` trailer without `update-type:` as a security update
    that is released right away. Only advisory fixes carry that trailer.
    """
    parts = []
    if not updated and not tauri:
        parts.append("update crates with a security advisory as far as their requirements allow")
    if updated:
        parts.append("bump " + ", ".join(u["name"] for u in updated) + " for security advisories")
    parts += [f"bump {change.split(' (')[0]}" for change in tauri]
    subject = f"chore(deps): {'; '.join(parts)} in /tauri"

    body = []
    for u in updated:
        body.append(f"- {u['name']} {u['old']} → {u['new']} ({', '.join(u['ids'])})")
    for change in tauri:
        body.append(f"- {change}")
    body += ["", "Opened by lock-sync.yml: updates Dependabot does not make (see lock_sync.py)."]
    if updated:
        body += ["", "updated-dependencies:"]
        for u in updated:
            body += [f"- dependency-name: {u['name']}",
                     f"  dependency-version: {u['new']}",
                     "  dependency-type: indirect"]
    return subject + "\n\n" + "\n".join(body) + "\n"


def write_env_file(variable: str, text: str) -> None:
    path = os.environ.get(variable)
    if path:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)


def main() -> int:
    tauri_only = "--tauri-only" in sys.argv[1:]
    locks_before = (read(CARGO_LOCK), read(PACKAGE_LOCK))

    updated, advisory_problems = ([], []) if tauri_only else fix_advisories()
    tauri, tauri_problems = align_tauri()
    problems = advisory_problems + tauri_problems

    for problem in problems:
        print(f"::warning::{problem}")
    # From the files, not from the lists: a crate that moved without fixing its
    # advisory is still a change worth keeping.
    changed = (read(CARGO_LOCK), read(PACKAGE_LOCK)) != locks_before
    if changed:
        text = message(updated, tauri)
        print("\n" + text)
        write_env_file("LOCK_SYNC_MESSAGE", text)
    write_env_file("LOCK_SYNC_PROBLEMS", "\n".join(f"- {p}" for p in problems) + "\n" if problems else "")

    emit(changed=str(changed).lower(), security=str(bool(updated)).lower(),
         problems=str(bool(problems)).lower())
    return 0


if __name__ == "__main__":
    sys.exit(main())
