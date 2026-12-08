"""Tauri versions on both sides of the app: the npm packages and the Rust crates.

`tauri build` refuses to build when an npm package and its Rust crate differ in
major.minor ("Found version mismatched Tauri packages"). Dependabot updates npm
and cargo in separate pull requests, and on the Rust side it updates crate by
crate while the whole tauri family has to move together, so master can end up
holding e.g. @tauri-apps/api 2.13 next to tauri 2.12.

Shared by prepare-dep-release.py (no release while the sides differ),
lock_sync.py (bring the side that is behind along) and release.yml (is this
release a Tauri minor that should be tried by hand first).
"""

import json
import re

PACKAGE_LOCK = "tauri/package-lock.json"
CARGO_LOCK = "tauri/src-tauri/Cargo.lock"

CRATE = re.compile(r'\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"')


def minor(version: str) -> str:
    return ".".join(version.split(".")[:2])


def version_key(version: str) -> tuple[int, ...]:
    """Sort key on the numeric X.Y.Z part; tolerates suffixes like 2.14.0-rc.1."""
    return tuple(int(p) for p in re.findall(r"\d+", version)[:3])


def newest(versions: list[str]) -> str:
    return max(versions, key=version_key)


def npm_versions(text: str) -> dict[str, str]:
    """@tauri-apps packages installed at the top level, without the scope."""
    lock = json.loads(text)
    return {
        path.removeprefix("node_modules/@tauri-apps/"): meta.get("version", "")
        for path, meta in lock.get("packages", {}).items()
        if path.startswith("node_modules/@tauri-apps/") and path.count("node_modules/") == 1
    }


def crate_versions(text: str) -> dict[str, list[str]]:
    """Every crate in Cargo.lock with all its versions (a crate can appear twice)."""
    crates: dict[str, list[str]] = {}
    for name, version in CRATE.findall(text):
        crates.setdefault(name, []).append(version)
    return crates


def pairs(npm: dict[str, str]) -> dict[str, str]:
    """npm package (without scope) -> the Rust crate it has to match."""
    return {"api": "tauri"} | {name: f"tauri-{name}" for name in npm if name.startswith("plugin-")}


def mismatches(npm: dict[str, str], crates: dict[str, list[str]]) -> list[dict[str, str]]:
    """Pairs whose npm package and Rust crate differ in major.minor."""
    found = []
    for name, crate in sorted(pairs(npm).items()):
        if name not in npm or crate not in crates:
            continue
        rust = newest(crates[crate])
        if minor(npm[name]) != minor(rust):
            found.append({"npm": f"@tauri-apps/{name}", "npm_version": npm[name],
                          "crate": crate, "crate_version": rust})
    return found


def read_mismatches() -> list[dict[str, str]]:
    """mismatches() for the lock files in the working tree."""
    with open(PACKAGE_LOCK, encoding="utf-8") as handle:
        npm = npm_versions(handle.read())
    with open(CARGO_LOCK, encoding="utf-8") as handle:
        crates = crate_versions(handle.read())
    return mismatches(npm, crates)


def describe(pair: dict[str, str]) -> str:
    return f"{pair['crate']} ({pair['crate_version']}) : {pair['npm']} ({pair['npm_version']})"
