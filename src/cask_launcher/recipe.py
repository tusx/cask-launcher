import hashlib
import os
from pathlib import Path
import re
import stat
import tomllib
from dataclasses import dataclass


class Invalid(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise Invalid(message)


def fields(table, names):
    require(isinstance(table, dict) and set(table) == set(names.split()),
            f"expected exactly these fields: {names}")


def relative(value):
    require(type(value) is str and all(
        re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9 _.+-]*", part)
        for part in value.split("/")
    ), f"invalid relative path: {value!r}")
    return Path(value)


def plain(path):
    require(path == path.resolve(), f"symlink or noncanonical path: {path}")
    return path


def ref(value, kind):
    name = r"net\.lutris\.Lutris" if kind == "app" else r"[A-Za-z][\w-]*(?:\.[A-Za-z][\w-]*)+"
    require(type(value) is str and re.fullmatch(
        rf"{kind}/{name}/[a-z0-9_]+/[A-Za-z0-9][A-Za-z0-9._-]*", value, re.ASCII
    ), f"invalid {kind} ref")
    return value


@dataclass(frozen=True)
class Recipe:
    state: Path
    game: Path
    exe: Path
    proton: Path
    digest: str
    app: str
    runtime: str
    app_commit: str
    runtime_commit: str


def load(filename):
    path = plain(Path(filename).absolute())
    root = path.parent
    require(not any(c in str(root) for c in ":\n\r\t"), "unsupported bundle path")
    require(path.is_file(), "recipe must be a regular file")
    with path.open("rb") as stream:
        data = tomllib.load(stream)
    fields(data, "schema id game proton flatpak")
    require(type(data["schema"]) is int and data["schema"] == 1, "unsupported schema")
    ident = data["id"]
    require(type(ident) is str and re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", ident),
            "invalid recipe id")
    g, p, f = (data[k] for k in ("game", "proton", "flatpak"))
    fields(g, "directory executable")
    fields(p, "directory sha256")
    fields(f, "app runtime app_commit runtime_commit")
    game, proton = relative(g["directory"]), relative(p["directory"])
    require(game.parent == Path("games") and proton.parent == Path("tools"),
            "use games/<name> and tools/<name>")
    game, proton = plain(root / game), plain(root / proton)
    exe = plain(game / relative(g["executable"]))
    require(exe.suffix.lower() == ".exe" and exe.is_file(), "missing Windows .exe")
    require(proton.is_dir() and (proton / "proton").is_file(), "missing Proton launcher")
    for pin in (p["sha256"], f["app_commit"], f["runtime_commit"]):
        require(type(pin) is str and re.fullmatch(r"[a-f0-9]{64}", pin), "invalid pin")
    return Recipe(plain(root / ".cask-state" / ident), game, exe, proton, p["sha256"],
                  ref(f["app"], "app"), ref(f["runtime"], "runtime"),
                  f["app_commit"], f["runtime_commit"])


def inspect_tree(root, *, fingerprint):
    """Walk without following links. Frame metadata and content hashes unambiguously."""
    digest = hashlib.sha256(b"cask-tree-v1\0")
    def visit(directory):
        for item in sorted(directory.iterdir(), key=lambda p: os.fsencode(p.name)):
            mode = item.lstat().st_mode
            payload = b""
            if stat.S_ISLNK(mode):
                target = os.readlink(item)
                require(not os.path.isabs(target) and item.resolve().is_relative_to(root),
                        f"link escapes input tree: {item}")
                payload = os.fsencode(target)
            elif stat.S_ISREG(mode):
                if fingerprint:
                    with item.open("rb") as stream:
                        payload = hashlib.file_digest(stream, "sha256").digest()
            else:
                require(stat.S_ISDIR(mode), f"unsupported file type: {item}")
            if fingerprint:
                for value in (os.fsencode(item.relative_to(root)), str(mode).encode(), payload):
                    digest.update(len(value).to_bytes(8, "big"))
                    digest.update(value)
            if stat.S_ISDIR(mode):
                visit(item)
    visit(root)
    return digest.hexdigest()
