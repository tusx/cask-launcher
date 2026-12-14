# Cask Launcher

Cask Launcher runs a locally supplied Windows game with an installed Proton build inside the Lutris Flatpak environment. The CLI uses Python 3.11+ and the standard library. It uses the system-wide Flatpak installation and starts Proton directly, so no Lutris library entry or Steam client login is needed.

## Prepare a bundle

Install the wheel into a Python environment with the following command.

```sh
python3 -m pip install --no-index --no-deps dist/cask_launcher-0.1.0-py3-none-any.whl
```

Supply a game you are legally entitled to run and a trusted, already-installed Proton build. Place copies in a private bundle on a local Linux filesystem that supports executable files, Unix modes and advisory locks. Preserve the Proton tree's modes and relative links. Choose a normal user-writable directory that Flatpak can bind at the same absolute path. Avoid system trees, Flatpak-managed directories, symlinked ancestors and paths containing colons or control characters.

```text
bundle/
  aot3.toml
  games/aot3/Game.exe
  tools/proton/proton
  tools/proton/...        (the rest of the Proton installation)
```

Copy the example from [the source package](src/cask_launcher/recipes/aot3.toml), or extract it from the installed wheel in your bundle directory.

```sh
python3 -c 'from importlib.resources import files; print(files("cask_launcher").joinpath("recipes/aot3.toml").read_text(), end="")' > aot3.toml
```

The AOT3 example is illustrative. The campaign was demonstrated once on Debian, and cutscenes sometimes appeared black. The executable name, architecture and runtime branch in the example are placeholders. The demonstration does not establish compatibility with this launcher or a particular set of pins.

## Compute pins and launch

Use Flatpak 1.16+ with Lutris and its declared runtime already installed system-wide. Find the installed app ref, then put its full four-part value in the recipe's `flatpak.app` field.

```sh
flatpak info --system --show-ref net.lutris.Lutris
cask-launch check --print-pins aot3.toml
```

Pin discovery reads the local trees and Flatpak deployment metadata. It accepts the example's syntactically valid placeholder pins. Copy the printed `sha256` into `[proton]`, and the printed `app`, `runtime`, `app_commit` and `runtime_commit` into `[flatpak]`. Inspect the local sources before accepting these values. A matching hash establishes consistency with the selected installation.

```sh
cask-launch check aot3.toml
cask-launch setup aot3.toml
cask-launch run aot3.toml
```

`check` verifies the inputs and pins without creating state. `setup` creates private state under `.cask-state/<id>/` and records the configuration. It is safe to repeat for the same configuration. On first launch Proton initializes its prefix in `data/compat/pfx`. The game and Proton directories are read-only. Keep saves in the prefix or writable state. Games requiring writes beside their executable may fail. A directory lock serializes setup and play for a given ID. The CLI returns the Flatpak process's exit status on normal exit.

After an update, review the new pins and use a new recipe ID for a fresh prefix. Moving the bundle also needs a new ID because its record binds the absolute paths. Retain the old state if you need its saves.

## Recipe schema v1

Every field below is required. Extra fields and tables are errors. Recipe files contain data only.

| Field | Accepted value |
| --- | --- |
| `schema` | TOML integer `1` |
| `id` | 1–64 lowercase ASCII letters, digits and hyphens, starting with a letter or digit |
| `game.directory` | `games/<name>` relative to the recipe |
| `game.executable` | Relative regular file inside the game directory, with a case-insensitive `.exe` suffix |
| `proton.directory` | `tools/<name>` containing the executable `proton` launcher |
| `proton.sha256` | Lowercase 64-digit hex tree digest |
| `flatpak.app` | `app/net.lutris.Lutris/<arch>/<branch>` |
| `flatpak.runtime` | Full `runtime/<id>/<arch>/<branch>` ref declared by that app |
| `flatpak.app_commit`, `flatpak.runtime_commit` | Installed OSTree commits, each 64 lowercase hex digits |

Each recipe path component begins with an ASCII letter, digit or underscore. Subsequent characters can also include spaces, dots, hyphens and plus signs. Directory traversal and symlinked configured paths are rejected. Relative links inside input trees must resolve inside the same tree. Special files are rejected. Tree hashing covers descendant names, types, Unix modes, regular-file contents and symlink text in deterministic order. Game contents are owner-supplied and are not hashed.

## Execution boundary and compatibility

The launcher uses fixed argument vectors. It asks Flatpak to run the exact Lutris commit and declared runtime ref and commit, drops inherited sandbox permissions, resets inherited filesystem grants, disables network sharing and adds back three bind mounts. A fixed bootstrap in the runtime's isolated Python checks the reported app and runtime commits and the mount table before executing the pinned Proton launcher with `run` and the absolute game executable. A missing bind, writable input mount or shared-network report aborts launch.

The writable bind contains the compatibility directory, an empty client directory and isolated home/XDG directories. Lutris itself is never started. Standard Flatpak runtime files and sandbox-managed storage can also be present. Session bus access and the documents portal are disabled. Display, audio and acceleration use X11 or XWayland, shared IPC, PulseAudio and DRI. Those interfaces expose host services. Use trusted games, Proton builds and local installations. Keep the bundle private and stable while checking and running it. The launcher does not defend against another process owned by the same user modifying inputs or state. Runtime extensions, graphics drivers and the host kernel are outside the two Flatpak commit pins.

The selected runtime must provide `/usr/bin/python3` and the libraries required by the selected Proton build. Some builds depend on Steam's runtime, client files or services. Games needing network services, client authentication, launch-time installation, special arguments or DRM integration are outside this workflow. Cask supplies no games, downloads, assets or DRM handling.

## Offline development and verification

Run the source fixture suite with Python 3.11 or newer. To keep temporary fixture directories inside the checkout, set `TMPDIR` to an existing local directory.

```sh
PYTHONPATH=src python3 -m unittest discover -s tests -v
```

In a build environment containing pip and setuptools 77+ with wheel support, build offline. Install the result in a clean virtual environment and exercise the installed entry point.

```sh
python3 -m pip wheel --no-index --no-deps --no-build-isolation --wheel-dir dist .
python3 -m venv .smoke
.smoke/bin/python -m pip install --no-index --no-deps dist/cask_launcher-0.1.0-py3-none-any.whl
.smoke/bin/cask-launch --help
CASK_TEST_ENTRY="$PWD/.smoke/bin/cask-launch" .smoke/bin/python -I -m unittest discover -s tests -v
```

Tests use synthetic files and a subprocess fixture in place of Flatpak. The installed-entry pass redirects Flatpak lookup inside a test interpreter and runs the wheel's generated console script. Bootstrap tests supply simulated Flatpak metadata and Linux mount tables. A successful suite verifies recipe handling, state, pins and launch construction. Live graphics, audio, runtime compatibility and gameplay require an owner-supplied installation.
