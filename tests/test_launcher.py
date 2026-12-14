import contextlib
import fcntl
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from cask_launcher import cli, recipe, sandbox


# The optional installed-wheel pass runs the generated console script in an
# isolated interpreter. Only Flatpak lookup is redirected to our subprocess fixture.
INSTALLED_ENTRY = os.environ.get("CASK_TEST_ENTRY")


class LauncherTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.proton = self.root / "tools/proton"
        self.game = self.root / "games/aot3"
        self.game.mkdir(parents=True)
        self.proton.mkdir(parents=True)
        self.exe = self.game / "Game.exe"
        self.exe.touch()
        self.tool = self.proton / "proton"
        self.tool.write_text("fixture only")
        self.tool.chmod(0o755)
        self.config = self.root / "recipe.toml"
        self.app = "app/net.lutris.Lutris/x86_64/stable"
        self.runtime = "runtime/org.gnome.Platform/x86_64/48"
        self.db = {"version": "Flatpak 1.16.6", "exit_code": 0, "refs": {
            self.app: {"--show-ref": self.app, "--show-commit": "a" * 64,
                       "--show-runtime": self.runtime[8:]},
            self.runtime: {"--show-ref": self.runtime, "--show-commit": "b" * 64}}}
        self.write_db()
        mock_tool = self.root / "flatpak"
        shutil.copyfile(Path(__file__).with_name("fixture_flatpak.py"), mock_tool)
        mock_tool.chmod(0o700)
        self.addCleanup(patch.stopall)
        patch.dict(os.environ, {"HOME": str(self.root)}, clear=True).start()
        patch.object(os, "defpath", str(self.root)).start()
        template = Path(recipe.__file__).parent / "recipes/aot3.toml"
        self.config.write_bytes(template.read_bytes())
        self.set_pins()
        self.state = self.root / ".cask-state/aot3"
        self.launch = self.root / "launch.json"

    def set_pins(self):
        digest = recipe.inspect_tree(self.proton, fingerprint=True)
        s = self.config.read_text()
        for value in [digest, "a" * 64, "b" * 64]:
            s = s.replace("0" * 64, value, 1)
        self.config.write_text(s)

    def write_db(self):
        (self.root / "installation.json").write_text(json.dumps(self.db))

    def invoke(self, command, *args, expected=0):
        if INSTALLED_ENTRY:
            bootstrap = ("import os,runpy,sys; os.defpath=sys.argv.pop(1); "
                         "sys.argv.pop(0); runpy.run_path(sys.argv[0], run_name='__main__')")
            result = subprocess.run([sys.executable, "-I", "-B", "-c", bootstrap, str(self.root),
                                     INSTALLED_ENTRY, command, str(self.config), *args],
                                    capture_output=True, text=True, env={"HOME": str(self.root)})
            self.assertEqual(result.returncode, expected, result.stderr)
            return result.stdout + result.stderr
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = cli.main([command, str(self.config), *args])
        self.assertEqual(code, expected, err.getvalue())
        return out.getvalue() + err.getvalue()

    def test_print_pins_and_check_are_read_only(self):
        self.assertIn(f'runtime = "{self.runtime}"', self.invoke("check", "--print-pins"))
        self.invoke("check")
        self.assertFalse(self.state.parent.exists())
        self.assertFalse(self.launch.exists())

    def test_setup_twice_then_run(self):
        self.invoke("setup")
        marker = self.state / "pins.json"
        before = marker.stat()
        self.invoke("setup")
        self.assertEqual(before.st_ino, marker.stat().st_ino)
        self.assertEqual(self.state.stat().st_mode & 0o777, 0o700)
        self.invoke("run")
        args = json.loads(self.launch.read_text())
        self.assertEqual(args[-4:], [str(self.game), str(self.proton), str(self.state / "data"), str(self.exe)])
        pos = args.index(self.app)
        self.assertEqual(args[pos-1:pos+4], ["--command=/usr/bin/python3", self.app, "-I", "-S", "-c"])
        self.assertEqual(args[pos+4], Path(sandbox.__file__).read_text())
        for flag in ("--system", "--sandbox", "--unshare=network", "--no-session-bus",
                     "--no-documents-portal", "--commit=" + "a" * 64,
                     "--runtime-commit=" + "b" * 64, "--runtime=" + self.runtime[8:],
                     f"--cwd={self.game}", f"--env=WINEPREFIX={self.state}/data/compat/pfx"):
            self.assertIn(flag, args)
        mounts = [a for a in args if "filesystem=" in a]
        self.assertEqual(mounts, ["--nofilesystem=host:reset", f"--filesystem={self.game}:ro",
                                  f"--filesystem={self.proton}:ro", f"--filesystem={self.state}/data:rw"])

    def test_requires_setup_and_propagates_exit(self):
        self.invoke("run", expected=1)
        self.assertFalse(self.launch.exists())
        self.invoke("setup")
        self.db["exit_code"] = 37
        self.write_db()
        self.invoke("run", expected=37)

    def test_rejects_unknown_schema_types_paths_and_commands(self):
        original = self.config.read_text()
        substitutions = [('schema = 1', 'schema = true'), ('schema = 1', 'schema = 2'),
                         ('[game]', '[game]\nargs = ["--exec"]'), ('"aot3"', '"../escape"'),
                         ('"Game.exe"', '"/game.exe"'), ('"Game.exe"', '"../Game.exe"'),
                         ('"games/aot3"', '"tools/proton"'), ('net.lutris.Lutris', 'com.other.App'),
                         ('"tools/proton"', '"tools/proton:rw"'), ('"Game.exe"', '123')]
        for old, new in substitutions:
            with self.subTest(new=new):
                self.config.write_text(original.replace(old, new))
                self.invoke("setup", expected=1)
        self.assertFalse(self.state.exists())

    def test_symlink_and_special_file_checks(self):
        link = self.proton / "link"
        link.symlink_to("../../games/aot3/Game.exe")
        self.assertIn("link escapes", self.invoke("check", "--print-pins", expected=1))
        link.unlink()
        os.mkfifo(link)
        self.assertIn("file type", self.invoke("check", expected=1))
        link.unlink()
        self.exe.unlink()
        self.exe.symlink_to(self.tool)
        self.assertIn("symlink", self.invoke("setup", expected=1))

    def test_hash_covers_contents_modes_and_link_targets(self):
        def digest():
            return recipe.inspect_tree(self.proton, fingerprint=True)
        values = [digest()]
        self.tool.write_text("other")
        values.append(digest())
        self.tool.chmod(0o700)
        values.append(digest())
        link = self.proton / "link"
        link.symlink_to("proton")
        values.append(digest())
        link.unlink()
        link.symlink_to("missing")
        values.append(digest())
        self.assertEqual(len(set(values)), len(values))

    def test_rechecks_all_pins(self):
        self.invoke("setup")
        for name, field, value in [(self.runtime, "--show-commit", "c" * 64),
                                   (self.app, "--show-commit", "d" * 64),
                                   (self.app, "--show-runtime", "missing")]:
            original = self.db["refs"][name][field]
            self.db["refs"][name][field] = value
            self.write_db()
            self.invoke("run", expected=1)
            self.db["refs"][name][field] = original
        self.write_db()
        self.tool.write_text("changed")
        self.assertIn("sha256 pin mismatch", self.invoke("run", expected=1))
        self.assertFalse(self.launch.exists())

    def test_state_for_changed_recipe_refused(self):
        self.invoke("setup")
        (self.game / "Other.exe").touch()
        self.config.write_text(self.config.read_text().replace("Game.exe", "Other.exe"))
        self.assertIn("different configuration", self.invoke("setup", expected=1))
        self.assertFalse(self.launch.exists())

    def test_symlinked_state_and_live_lock(self):
        self.invoke("setup")
        target = self.state / "data/compat/pfx"
        target.symlink_to(self.game)
        self.invoke("run", expected=1)
        target.unlink()
        fd = os.open(self.state, os.O_RDONLY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            self.invoke("run", expected=1)
        finally:
            os.close(fd)
        self.assertFalse(self.launch.exists())

    def test_unsupported_or_missing_flatpak(self):
        self.db["version"] = "Flatpak 1.14.0"
        self.write_db()
        self.assertIn("1.16+", self.invoke("setup", expected=1))
        (self.root / "flatpak").unlink()
        self.assertIn("flatpak", self.invoke("setup", expected=1))
        self.assertFalse(self.state.exists())

    def test_host_environment_allowlist(self):
        with patch.dict(os.environ, {"WINEPREFIX": "/wrong", "LD_PRELOAD": "wrong",
                                     "STEAM_COMPAT_DATA_PATH": "/wrong", "TOKEN": "fixture"}):
            self.assertFalse({"WINEPREFIX", "LD_PRELOAD", "STEAM_COMPAT_DATA_PATH", "TOKEN"}
                             .intersection(cli.host_env()))


class BootstrapTest(unittest.TestCase):
    info = "[Instance]\napp-commit=a\nruntime-commit=b\n[Context]\nshared=ipc;\n"
    mounts = ("1 0 0:1 / /game\\040dir ro - tmpfs none rw\n"
              "2 0 0:2 / /tool ro - tmpfs none rw\n"
              "3 0 0:3 / /state rw - tmpfs none rw\n")

    def test_validated_exec(self):
        argv = ["-c", "a", "b", "/game dir", "/tool", "/state", "/game dir/Game.exe"]
        with patch.object(sys, "argv", argv), patch.object(Path, "read_text",
                side_effect=[self.info, self.mounts]), patch.object(os, "execv") as execv:
            sandbox.main()
        execv.assert_called_once_with("/tool/proton", ["/tool/proton", "run", "/game dir/Game.exe"])

    def test_refuses_wrong_deployment_network_and_mounts(self):
        cases = [(self.info.replace("commit=b", "commit=c"), self.mounts),
                 (self.info.replace("ipc;", "ipc;network;"), self.mounts),
                 (self.info, self.mounts.replace("/tool ro", "/tool rw")),
                 (self.info, self.mounts.replace("/state rw", "/other rw")),
                 (self.info, self.mounts + "4 0 0:4 / /tool/child rw - tmpfs none rw")]
        for info, mounts in cases:
            with self.subTest(info=info, mounts=mounts), self.assertRaises(ValueError):
                sandbox.verify(info, mounts, "a", "b", "/game dir", "/tool", "/state")
