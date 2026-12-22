"""Local check selection and timing for scripts/dev.sh. Uses only the standard library."""

import json
import os
import subprocess
import sys
import time
from pathlib import Path

DEV = "scripts/dev.sh"
GUI = "hydrus-gui"
JOBS = os.environ.get("DEV_JOBS", "4")
INTERPRETED = os.environ.get("DEV_UI") == "interpreted"
UI_FLAGS = ["--no-default-features", "--features", "interpreted-ui"] if INTERPRETED else []


def output(*args):
    return subprocess.check_output(args, text=True)


def cargo(command, *args):
    return ["cargo", command, "--locked", "-j", JOBS, *args]


def changes():
    # Include staged, unstaged and new files. Don't turn a Git error into an empty plan.
    if subprocess.run(
        ["git", "show-ref", "--verify", "--quiet", "refs/remotes/origin/master"], check=False
    ).returncode:
        subprocess.run(
            ["git", "fetch", "-q", "origin", "master:refs/remotes/origin/master"], check=True
        )
    base = output("git", "merge-base", "HEAD", "origin/master").strip()
    subprocess.run(["git", "diff", "--check", base], check=True)
    paths = output("git", "diff", "--no-renames", "--name-only", "-z", base)
    paths += output("git", "ls-files", "--others", "--exclude-standard", "-z")
    return {Path(p) for p in paths.split("\0") if p}


def workspace():
    data = json.loads(output("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"))
    return {p["name"]: p for p in data["packages"]}


def affected(packages, paths):
    roots = {
        Path(p["manifest_path"]).parent.relative_to(Path.cwd()): name
        for name, p in packages.items()
    }
    names = {name for root, name in roots.items() if any(root in path.parents for path in paths)}
    if any(path.parts[0] == "generated" for path in paths):
        names.add(GUI)
    # Changes to workspace dependencies or configuration can affect any member.
    if paths.intersection(
        map(Path, ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml"])
    ):
        names.update(packages)
    return sorted(names)


def scripts(paths, full):
    for path in sorted(Path("scripts").glob("*.sh")):
        yield ["bash", "-n", path]
    yield ["python3", "scripts/track.py", "check"]
    if full or any(p.parts[0] == "scripts" for p in paths):
        yield ["python3", "scripts/test_validate.py"]


def clippy(names, lane):
    others = [arg for name in names if name != GUI for arg in ("-p", name)]
    if others:
        yield cargo("clippy", *others, "--all-targets", "--", "-D", "warnings")
    if GUI in names:
        targets = ["--lib", "--bins", "--test", "lane_" + lane] if lane else ["--all-targets"]
        yield cargo("clippy", "-p", GUI, *UI_FLAGS, *targets, "--", "-D", "warnings")


def unit_tests(package):
    kinds = {kind for t in package["targets"] for kind in t["kind"]}
    flags = [flag for kind, flag in [("lib", "--lib"), ("bin", "--bins")] if kind in kinds]
    if flags:
        name = package["name"]
        yield cargo("test", "-p", name, *(UI_FLAGS if name == GUI else []), *flags)


def integration_tests(package, paths, lane):
    """Run edited integration targets. Narrow the large gui/model binaries by module."""
    name = package["name"]
    root = Path(package["manifest_path"]).parent.relative_to(Path.cwd())
    for target in package["targets"]:
        if "test" not in target["kind"]:
            continue
        test = target["name"]
        entry = Path(target["src_path"]).relative_to(Path.cwd())
        if test in ("gui", "model") and entry.name == "main.rs":
            # Source, Slint and test modules commonly share an area name.
            stems = {p.stem for p in paths if root in p.parents}
            stems.update(s.removesuffix("_window") for s in list(stems))
            modules = {
                s + "::" for s in stems if s != "main" and (entry.parent / (s + ".rs")).is_file()
            }
            # Nested flow tests are registered under flows/mod.rs.
            edited = [p.relative_to(entry.parent) for p in paths if entry.parent in p.parents]
            if any(p.parts[0] == "flows" for p in edited):
                modules.add("flows::")
            if not modules:
                if not edited:
                    continue
                # A shared helper or the registration file alone changed.
                # Smoke test the About dialog. CI exercises every consumer.
                modules.add("about::")
            modules = sorted(modules)
            if test == "gui" and lane:
                test = "lane_" + lane
        elif entry in paths or (
            entry.name == "main.rs" and any(entry.parent in p.parents for p in paths)
        ):
            modules = []
        else:
            continue
        yield cargo(
            "test", "-p", name, *(UI_FLAGS if name == GUI else []), "--test", test, "--", *modules
        )


def gui_suite(package):
    if not INTERPRETED:
        yield cargo("test", "-p", GUI)
        return
    yield from unit_tests(package)
    # Cargo discovers tests/gui/main.rs as well as tests/*.rs and explicit targets.
    tests = {t["name"] for t in package["targets"] if "test" in t["kind"]}
    if "gui" not in tests:
        raise ValueError("Cargo did not discover the gui integration suite")
    for test in sorted(tests - {"gui"}):
        if not test.startswith("lane_"):
            yield cargo("test", "-p", GUI, *UI_FLAGS, "--test", test)
    yield cargo("test", "-p", GUI, *UI_FLAGS, "--doc")
    yield [DEV, "gui"]


def plan(command, requested):
    full = command == "full"
    if full or command == "test":
        os.environ.pop("DEV_LANE", None)
    lane = os.environ.get("DEV_LANE")
    if command not in ("lint", "test") and requested:
        raise ValueError(f"{command} takes no arguments")
    if command == "test" and not requested:
        raise ValueError("test needs at least one crate")

    paths = set() if full or requested else changes()
    packages = workspace()
    names = requested or (sorted(packages) if full else affected(packages, paths))
    for name in names:
        if name not in packages:
            raise ValueError(f"Unknown crate {name}")
    print("Crates:", ", ".join(names) or "none changed", flush=True)

    stages = {}
    if command == "quick":
        files = sorted(p for p in paths if p.suffix == ".rs" and p.is_file())
        if files:
            stages["Formatting"] = [
                [
                    "rustfmt",
                    "--edition",
                    "2024",
                    "--check",
                    "--config",
                    "skip_children=true",
                    *files,
                ]
            ]
    elif command != "test" and not (command == "lint" and lane):
        # Lane-specific lint must tolerate unfinished work in other lanes.
        stages["Formatting"] = [["cargo", "fmt", "--all", "--check"]]
    if command in ("quick", "pre-push", "full"):
        for path in Path("scripts").glob("*.py"):
            compile(path.read_bytes(), str(path), "exec")
        stages["Scripts and tracker"] = list(scripts(paths, full))
        if full or any(p.suffix == ".slint" for p in paths):
            stages["Slint"] = [[DEV, "slint"]]
    if command == "quick":
        return stages
    if GUI in names and not INTERPRETED:
        stages["Compiled UI"] = [[DEV, "ui"]]
    if command != "test":
        stages["Clippy"] = list(clippy(names, lane))
    if full:
        stages["Workspace tests"] = [cargo("test", "--workspace", "--exclude", GUI)]
        stages["GUI tests"] = list(gui_suite(packages[GUI]))
    elif command == "test":
        for name in names:
            stages[name] = (
                list(gui_suite(packages[name])) if name == GUI else [cargo("test", "-p", name)]
            )
    elif command == "pre-push":
        # Keep the heavy GUI crate last within each stage.
        ordered = [packages[n] for n in sorted(names, key=lambda n: n == GUI)]
        stages["Unit tests"] = [cmd for p in ordered for cmd in unit_tests(p)]
        stages["Integration tests"] = [
            cmd for p in ordered for cmd in integration_tests(p, paths, lane)
        ]
    return stages


def validate(command, requested):
    start = before = time.monotonic()
    label = "Configuration"
    results = {label: "SKIP"}
    try:
        stages = plan(command, requested)
        results[label] = f"PASS  {time.monotonic() - before:6.1f}s"
        results.update(dict.fromkeys(stages, "SKIP"))
        for label, commands in stages.items():
            if not commands:
                continue
            print(f"\n== {label} ==", flush=True)
            before = time.monotonic()
            for args in commands:
                subprocess.run(args, check=True)
            results[label] = f"PASS  {time.monotonic() - before:6.1f}s"
    except (
        OSError,
        SyntaxError,
        ValueError,
        subprocess.CalledProcessError,
        KeyboardInterrupt,
    ) as error:
        results[label] = f"FAIL  {time.monotonic() - before:6.1f}s"
        sys.exit(f"dev.sh: {error}")
    finally:
        print()
        for name, result in results.items():
            print(f"{name:22} {result}")
        print(f"Total {time.monotonic() - start:.1f}s", flush=True)


if __name__ == "__main__":
    validate(sys.argv[1], sys.argv[2:])
