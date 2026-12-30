#!/usr/bin/env python3
"""Check the workspace crate dependency graph against MODULE_CONTRACTS section 0.

Checks normal, dev and build dependencies reported by cargo metadata.
"""
import json
import subprocess
import sys

ALLOWED = {
    "acc-model": set(),
    "acc-ingest": {"acc-model"},
    "acc-engine": {"acc-model"},
    "acc-store": {"acc-model"},
    "acc-export": {"acc-model"},
    "acc-app": {"acc-model", "acc-ingest", "acc-engine", "acc-store", "acc-export"},
    "acc-desktop": {"acc-app", "acc-model"},
}

# R-10: acc-engine must not depend on these external crates.
ENGINE_FORBIDDEN_EXTERNAL = {"calamine", "rusqlite", "tauri", "tokio"}

def main() -> int:
    raw = subprocess.check_output(["cargo", "metadata", "--no-deps", "--format-version", "1"])
    meta = json.loads(raw)
    workspace_names = {p["name"] for p in meta["packages"]}
    errors = []
    unknown = sorted(workspace_names - set(ALLOWED))
    if unknown:
        errors.append(f"unknown workspace crate(s) not in MODULE_CONTRACTS section 0: {', '.join(unknown)}")
    for pkg in meta["packages"]:
        name = pkg["name"]
        if name not in ALLOWED:
            continue
        for dep in pkg["dependencies"]:
            dep_name = dep["name"]
            kind = dep.get("kind") or "normal"
            if dep_name in workspace_names:
                if dep_name not in ALLOWED[name]:
                    errors.append(
                        f"forbidden edge: {name} -> {dep_name} ({kind}); allowed: "
                        f"{sorted(ALLOWED[name]) or 'none'}"
                    )
            elif name == "acc-engine" and dep_name in ENGINE_FORBIDDEN_EXTERNAL:
                errors.append(f"R-10 violation: acc-engine -> {dep_name} ({kind})")
    if errors:
        print("dependency graph check FAILED:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print("dependency graph check passed")
    for name in sorted(ALLOWED):
        internal = sorted(ALLOWED[name])
        print(f"  {name}: internal deps = {internal or 'none'}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
