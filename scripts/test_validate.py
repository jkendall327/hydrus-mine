"""Exercise the real dev.sh entry point without building the Rust workspace."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


class DevTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("DEV_", "GIT_"))}
        self.env.update(
            PATH=f"{self.root}:{self.env['PATH']}",
            RUST_LOG="error",
            TZ="America/Los_Angeles",
            DEV_JOBS="1",
        )
        scripts = self.root / "scripts"
        scripts.mkdir()
        for name in ("dev.sh", "validate.py"):
            shutil.copy(Path(__file__).with_name(name), scripts)
        for name in ("track.py", "test_validate.py"):
            (scripts / name).touch()
        self.gui = self.root / "crates/hydrus-gui"
        (self.gui / "tests/gui").mkdir(parents=True)
        (self.gui / "tests/gui/main.rs").touch()
        (self.gui / "tests/flat.rs").touch()
        self.executable(
            "cargo",
            r"""
if [[ $1 == run ]]; then exit 0; fi
echo "$* [$TZ,${RUST_LOG-unset}]" >> "$PWD/calls"
if [[ $1 == metadata ]]; then
    gui="$PWD/crates/hydrus-gui"
    echo '{"packages":[{"name":"hydrus-gui","manifest_path":"'"$gui"'/Cargo.toml","targets":[
      {"name":"hydrus_gui","kind":["lib"]},
      {"name":"gui","kind":["test"],"src_path":"'"$gui"'/tests/gui/main.rs"},
      {"name":"flat","kind":["test"],"src_path":"'"$gui"'/tests/flat.rs"}]}]}'
elif [[ $1 == "${FAIL_STEP:-}" ]]; then
    exit 9
elif [[ $* == *--no-run* ]]; then
    echo '{"target":{"name":"gui","kind":["test"]},"executable":"'"$PWD"'/gui-tests"}'
fi
""",
        )
        self.executable(
            "gui-tests",
            """
if [[ $1 == --list ]]; then
    echo 'first::example: test'
    echo 'second::example: test'
else
    echo "$*" >> ../../calls
    if [[ $* == *first* && -n ${FAIL_GUI:-} ]]; then exit 1; fi
    echo 'test result: ok. 1 passed'
fi
""",
        )
        for args in (
            ["init", "-q"],
            ["add", "."],
            ["commit", "-qm", "fixture"],
            ["update-ref", "refs/remotes/origin/master", "HEAD"],
        ):
            subprocess.run(
                [
                    "git",
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.org",
                    "-c",
                    "commit.gpgSign=false",
                    *args,
                ],
                cwd=self.root,
                env=self.env,
                check=True,
            )

    def executable(self, name, script):
        path = self.root / name
        path.write_text("#!/bin/bash\nset -eu\n" + script)
        path.chmod(0o755)

    def dev(self, command, *args, fail=False, **extra):
        result = subprocess.run(
            ["scripts/dev.sh", command, *args],
            check=False,
            cwd=self.root,
            env=self.env | extra,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        self.assertEqual(result.returncode != 0, fail, result.stdout)
        self.calls = (self.root / "calls").read_text()
        return result.stdout

    def test_quick_skips_builds(self):
        self.dev("quick")
        self.assertNotIn("clippy", self.calls)
        self.assertNotIn("test --locked", self.calls)

    def test_pre_push_selects_untracked_module_and_normalizes_environment(self):
        (self.gui / "tests/gui/new.rs").touch()
        out = self.dev("pre-push")
        self.assertIn("fmt --all --check", self.calls)
        self.assertLess(self.calls.index("clippy"), self.calls.index("test --locked"))
        self.assertIn("--features interpreted-ui --lib [UTC,unset]", self.calls)
        self.assertIn("--test gui -- new::", self.calls)
        self.assertNotIn("--test flat", self.calls)
        self.assertIn("Total", out)

    def test_failure_stops_before_expensive_stages(self):
        (self.gui / "tests/flat.rs").write_text("// changed\n")
        out = self.dev("pre-push", fail=True, FAIL_STEP="fmt")
        self.assertRegex(out, r"Formatting\s+FAIL")
        self.assertRegex(out, r"Unit tests\s+SKIP")
        self.assertNotIn("clippy", self.calls)

    def test_full_discovers_directory_and_flat_targets(self):
        self.dev("full", DEV_LANE="partial")
        self.assertIn("--workspace --exclude hydrus-gui", self.calls)
        self.assertIn("--test flat", self.calls)
        self.assertIn("--test gui --no-run", self.calls)
        self.assertIn("--exact second::example", self.calls)

    def test_lane_lint_is_isolated(self):
        self.dev("lint", "hydrus-gui", DEV_LANE="partial")
        self.assertNotIn("fmt --all", self.calls)
        self.assertIn("--test lane_partial", self.calls)

    def test_named_gui_suite_ignores_local_lane(self):
        self.dev("test", "hydrus-gui", DEV_LANE="partial")
        self.assertIn("--test gui --no-run", self.calls)
        self.assertNotIn("lane_partial", self.calls)

    def test_gui_failure_stops_scheduling(self):
        out = self.dev("full", fail=True, FAIL_GUI="yes")
        self.assertIn("Failed GUI module first", out)
        self.assertRegex(out, r"GUI tests\s+FAIL")
        self.assertNotIn("--exact second::example", self.calls)

    def test_explicit_ui_build_remains_compiled(self):
        self.dev("ui", DEV_UI="interpreted")
        self.assertIn("build --locked -j 1 -p hydrus-gui-ui-core", self.calls)


if __name__ == "__main__":
    unittest.main()
