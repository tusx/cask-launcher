#!/usr/bin/python3
"""Offline subprocess fixture. All inputs and outputs live beside this copy."""
import json
from pathlib import Path
import sys

root = Path(__file__).parent
db = json.loads((root / "installation.json").read_text())
args = sys.argv[1:]
if args == ["--version"]:
    print(db["version"])
elif len(args) == 4 and args[:2] == ["info", "--system"]:
    value = db["refs"].get(args[3], {}).get(args[2])
    if value is None:
        sys.exit("deployment or option unavailable")
    print(value)
elif args[:2] == ["run", "--system"]:
    (root / "launch.json").write_text(json.dumps(args))
    sys.exit(db["exit_code"])
else:
    sys.exit("unexpected flatpak request")
