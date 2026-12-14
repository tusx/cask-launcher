import argparse
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import NamedTemporaryFile

from .recipe import Invalid, inspect_tree, load, plain, ref, require


def host_env():
    keys = ("HOME", "DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS")
    return {**{k: os.environ[k] for k in keys if k in os.environ},
            "PATH": os.defpath, "LC_ALL": "C"}


def query(*args):
    result = subprocess.run(["flatpak", *args], env=host_env(), capture_output=True,
                            text=True, check=False)
    require(result.returncode == 0, f"flatpak {args[0]} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def discover(r):
    version = re.fullmatch(r"Flatpak (\d+)\.(\d+)\.\d+(?:[-+].*)?", query("--version"))
    require(version and tuple(map(int, version.groups())) >= (1, 16),
            "Flatpak 1.16+ required")
    def info(option, deployment):
        return query("info", "--system", option, deployment)
    require(info("--show-ref", r.app) == r.app, "unexpected installed Lutris ref")
    runtime = ref("runtime/" + info("--show-runtime", r.app), "runtime")
    require(info("--show-ref", runtime) == runtime, "unexpected installed runtime ref")
    commits = [info("--show-commit", name) for name in (r.app, runtime)]
    require(all(re.fullmatch(r"[0-9a-f]{64}", v) for v in commits), "invalid installed commit")
    require(os.access(r.proton / "proton", os.X_OK), "Proton launcher must be executable")
    inspect_tree(r.game, fingerprint=False)
    return {"sha256": inspect_tree(r.proton, fingerprint=True), "app": r.app,
            "runtime": runtime, "app_commit": commits[0], "runtime_commit": commits[1]}


@contextmanager
def locked_state(r, create):
    if create:
        for folder in (r.state.parent, r.state):
            plain(folder).mkdir(mode=0o700, exist_ok=True)
    for folder in (r.state.parent, r.state):
        info = plain(folder).stat()
        require(info.st_uid == os.getuid() and info.st_mode & 0o077 == 0,
                f"state directory must be owned by you and private: {folder}")
    fd = os.open(r.state, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield
    finally:
        os.close(fd)


def prepare(r, pins, setup):
    marker = plain(r.state / "pins.json")
    record = {"schema": 1, **pins, "game": str(r.game), "exe": str(r.exe),
              "proton": str(r.proton)}
    data = plain(r.state / "data")
    dirs = [plain(data / name) for name in ("compat", "client", "home")]
    plain(dirs[0] / "pfx")
    if marker.exists():
        require(marker.is_file() and json.loads(marker.read_bytes()) == record,
                "state belongs to a different configuration; use a new recipe id")
        require(all(d.is_dir() for d in dirs), "incomplete state")
        return
    require(setup, "run setup first")
    data.mkdir(mode=0o700, exist_ok=True)
    require(all(p in dirs and p.is_dir() and not any(p.iterdir()) for p in data.iterdir()),
            "refusing to adopt populated state")
    for directory in dirs:
        directory.mkdir(mode=0o700, exist_ok=True)
    with NamedTemporaryFile(mode="w", dir=r.state, delete=False) as stream:
        json.dump(record, stream, sort_keys=True)
    os.replace(stream.name, marker)


def launch(r):
    data = r.state / "data"
    compat = data / "compat"
    args = ["flatpak", "run", "--system", "--die-with-parent", "--sandbox", "--nofilesystem=host:reset",
            "--unshare=network", "--no-session-bus", "--no-a11y-bus", "--no-documents-portal",
            "--socket=x11", "--share=ipc", "--device=dri", "--socket=pulseaudio",
            f"--filesystem={r.game}:ro", f"--filesystem={r.proton}:ro",
            f"--filesystem={data}:rw", f"--commit={r.app_commit}",
            f"--runtime={r.runtime.removeprefix('runtime/')}", f"--runtime-commit={r.runtime_commit}", f"--cwd={r.exe.parent}",
            f"--env=HOME={data / 'home'}", f"--env=XDG_CONFIG_HOME={data / 'home/config'}",
            f"--env=XDG_DATA_HOME={data / 'home/data'}", f"--env=XDG_CACHE_HOME={data / 'home/cache'}",
            f"--env=XDG_STATE_HOME={data / 'home/state'}", f"--env=WINEPREFIX={compat / 'pfx'}",
            f"--env=STEAM_COMPAT_DATA_PATH={compat}",
            f"--env=STEAM_COMPAT_CLIENT_INSTALL_PATH={data / 'client'}",
            f"--env=STEAM_COMPAT_INSTALL_PATH={r.game}",
            "--command=/usr/bin/python3", r.app, "-I", "-S", "-c",
            Path(__file__).with_name("sandbox.py").read_text(), r.app_commit, r.runtime_commit,
            str(r.game), str(r.proton), str(data), str(r.exe)]
    return subprocess.run(args, env=host_env(), check=False).returncode


def main(argv=None):
    parser = argparse.ArgumentParser(prog="cask-launch")
    subs = parser.add_subparsers(dest="action", required=True)
    for action in ("check", "setup", "run"):
        sub = subs.add_parser(action)
        sub.add_argument("recipe", type=Path)
        if action == "check":
            sub.add_argument("--print-pins", action="store_true")
    args = parser.parse_args(argv)
    try:
        r = load(args.recipe)
        pins = discover(r)
        if getattr(args, "print_pins", False):
            for key, value in pins.items():
                print(f'{key} = "{value}"')
            return 0
        expected = {"sha256": r.digest, "app": r.app, "runtime": r.runtime,
                    "app_commit": r.app_commit, "runtime_commit": r.runtime_commit}
        for name in expected:
            require(pins[name] == expected[name], f"{name} pin mismatch")
        if args.action == "check":
            print("Inputs and pins verified.")
            return 0
        with locked_state(r, args.action == "setup"):
            prepare(r, pins, args.action == "setup")
            if args.action == "run":
                return launch(r)
            print(f"State ready at {r.state}")
            return 0
    except (OSError, ValueError, RuntimeError) as error:
        print(f"cask-launch: {error}", file=sys.stderr)
        return 1
