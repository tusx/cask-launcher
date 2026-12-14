"""Fixed bootstrap executed by the runtime's isolated Python before starting Proton."""
import configparser
import os
from pathlib import Path
import re
import sys


def verify(info_text, mount_text, app_commit, runtime_commit, game, proton, data):
    info = configparser.ConfigParser(interpolation=None, strict=False)
    info.read_string(info_text)
    for key, expected in (("app-commit", app_commit), ("runtime-commit", runtime_commit)):
        if info.get("Instance", key, fallback="") != expected:
            raise ValueError(f"sandbox {key} mismatch")
    if "network" in info.get("Context", "shared", fallback="").split(";"):
        raise ValueError("sandbox reports shared networking")
    required = {game: "ro", proton: "ro", data: "rw"}
    found = set()
    for line in mount_text.splitlines():
        columns = line.split()
        path = re.sub(r"\\([0-7]{3})", lambda m: chr(int(m[1], 8)), columns[4])
        options = columns[5].split(",")
        if path in required:
            if required[path] not in options:
                raise ValueError(f"unexpected mount permissions on {path}")
            found.add(path)
        elif any(path.startswith(root + "/") for root in (game, proton)) and "ro" not in options:
            raise ValueError(f"writable nested input mount: {path}")
    if found != set(required):
        raise ValueError("expected game, Proton and state bind mounts")


def main():
    app_commit, runtime_commit, game, proton, data, exe = sys.argv[1:]
    try:
        verify(Path("/.flatpak-info").read_text(), Path("/proc/self/mountinfo").read_text(),
               app_commit, runtime_commit, game, proton, data)
        tool = str(Path(proton) / "proton")
        os.execv(tool, [tool, "run", exe])
    except (OSError, ValueError, configparser.Error) as error:
        sys.exit(f"cask-launch sandbox: {error}")


if __name__ == "__main__":
    main()
