"""Generate Flatpak source entries from Cargo's authenticated registry checksums."""
import json
from pathlib import Path
import tomllib

sources = []
for package in tomllib.loads(Path("Cargo.lock").read_text())["package"]:
    if "source" not in package:
        assert package["name"] == "cake-launcher"
        continue
    assert package["source"] == "registry+https://github.com/rust-lang/crates.io-index"
    name = package["name"]
    crate = name + "-" + package["version"]
    dest = "vendor/" + crate
    pin = package["checksum"]
    sources.append(dict(type="archive", **{"archive-type": "tar-gzip"},
                        url=f"https://static.crates.io/crates/{name}/{crate}.crate",
                        sha256=pin, dest=dest))
    sources.append(dict(type="inline", contents=json.dumps(dict(files={},package=pin)),
                        dest=dest, **{"dest-filename": ".cargo-checksum.json"}))
print(json.dumps(sources, indent=2))
