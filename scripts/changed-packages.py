#!/usr/bin/env python3
"""The cargo arguments that cover what changed since the merge base with origin/main (committed,
staged, unstaged and untracked): `-p` for each changed package and every workspace package that
depends on it, `--workspace` when a file outside the packages changed (Cargo.lock, deny.toml, a
script), nothing when only documentation changed."""

import json
import os
import subprocess
import sys


def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout


def changed_files():
    base = run("git", "merge-base", "origin/main", "HEAD").strip()
    files = set(run("git", "diff", "--name-only", base).split())
    files |= set(run("git", "ls-files", "--others", "--exclude-standard").split())
    return files


def documentation(path):
    return path.endswith(".md") or path.startswith("docs/") or path.startswith("bench/")


def main():
    meta = json.loads(run("cargo", "metadata", "--format-version", "1"))
    root = meta["workspace_root"]
    members = {p["id"]: p for p in meta["packages"] if p["id"] in meta["workspace_members"]}
    dirs = {
        os.path.relpath(os.path.dirname(p["manifest_path"]), root) + "/": p["name"]
        for p in members.values()
    }
    changed = set()
    for f in changed_files():
        owner = next((name for d, name in dirs.items() if f.startswith(d)), None)
        if owner:
            changed.add(owner)
        elif not documentation(f):
            print("--workspace")
            return
    # Dependents, to a fixed point, over the workspace's own dependency edges.
    deps = {
        members[n["id"]]["name"]: {members[d]["name"] for d in n["dependencies"] if d in members}
        for n in meta["resolve"]["nodes"]
        if n["id"] in members
    }
    grew = True
    while grew:
        grew = False
        for name, uses in deps.items():
            if name not in changed and uses & changed:
                changed.add(name)
                grew = True
    print(" ".join(f"-p {name}" for name in sorted(changed)))


if __name__ == "__main__":
    sys.exit(main())
