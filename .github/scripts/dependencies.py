#!/usr/bin/env -S python3 -B
import json
import re
import subprocess
import sys
from pathlib import Path

LIST = Path(".github/unsafe-dependencies.txt")
REVIEWED_BY_CARGOHOLD = Path(".github/reviewed-by-cargohold.txt")
TARGETS = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "aarch64-apple-darwin"]
SKIPPED = {"tests", "benches", "examples"}
IGNORED = re.compile(
    r"""//[^\n]*|/\*.*?\*/|b?r(\#*)".*?"\1|"(?:\\.|[^"\\])*"|'(?:\\.[^']*|[^\\'])'""",
    re.DOTALL,
)
UNSAFE = re.compile(r"\bunsafe\b")


def has_unsafe(source):
    return bool(UNSAFE.search(IGNORED.sub(" ", source)))


def read_list(text):
    reviewed = {}
    for line in text.splitlines():
        if line.strip():
            name, _, reason = line.partition(" ")
            reviewed[name] = reason.strip()
    return reviewed


def read_tree(text):
    return {tuple(line.split()[:2]) for line in text.splitlines() if line.strip()}


def compiled():
    return read_tree(
        subprocess.check_output(
            ["cargo", "tree", "--workspace", "--all-features", "--locked", "--target", "all"]
            + ["--edges", "normal,build", "--prefix", "none", "--format", "{p}"],
            text=True,
        )
    )


def shipped(target, built, without=frozenset()):
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--all-features", "--filter-platform", target]
        )
    )
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    seen = set()
    members = {
        package["id"]
        for package in metadata["packages"]
        if package["id"] in metadata["workspace_members"] and package["name"] not in without
    }
    queue = list(members)
    while queue:
        package = queue.pop()
        if package in seen:
            continue
        seen.add(package)
        queue += [
            dependency["pkg"]
            for dependency in nodes[package]["deps"]
            if any(kind["kind"] != "dev" for kind in dependency["dep_kinds"])
        ]
    return [
        package
        for package in metadata["packages"]
        if package["id"] in seen
        and package["source"]
        and (package["name"], f"v{package['version']}") in built
    ]


def package_has_unsafe(package):
    root = Path(package["manifest_path"]).parent
    return any(
        has_unsafe(file.read_text(errors="replace"))
        for file in root.rglob("*.rs")
        if file.relative_to(root).parts[0] not in SKIPPED
    )


def main():
    built = compiled()
    packages = {package["id"]: package for target in TARGETS for package in shipped(target, built)}
    found = {package["name"] for package in packages.values() if package_has_unsafe(package)}
    reviewed = read_list(LIST.read_text() if LIST.exists() else "")
    shared = read_list(REVIEWED_BY_CARGOHOLD.read_text()) if REVIEWED_BY_CARGOHOLD.exists() else {}
    new = sorted(found - reviewed.keys() - shared.keys())
    gone = sorted(reviewed.keys() - found)
    no_reason = sorted(name for name, reason in reviewed.items() if not reason)

    print(f"{len(packages)} dependencies, {len(found)} contain unsafe")
    if new:
        print(f"\nReview these and add them to {LIST}, each with a reason:")
        print("\n".join(new))
    if gone:
        print(f"\nRemove these from {LIST}, they are gone or free of unsafe:")
        print("\n".join(gone))
    if no_reason:
        print("\nThese have no reason:")
        print("\n".join(no_reason))
    return 1 if new or gone or no_reason else 0


if __name__ == "__main__":
    sys.exit(main())
