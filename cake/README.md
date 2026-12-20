# Cake Launcher

Development preview for Linux. The only distribution target is Flatpak. A complete bundle install and two-distro validation are still required. The app ID is provisional. No repository rename, live migration or shortcut registration is part of this build.

The Python Cask CLI, its TOML schema, state and shortcuts stay in place. Continue using that CLI for old bundles. Cake uses a separate JSON format and catalog. For a new ordinary app, create a fresh profile with a new ID and select the executable again. There is no legacy prefix or pin conversion.

## Build from this checkout

On a disposable Wayland test system with Flatpak Builder, org.kde.Platform and org.kde.Sdk 6.11 and the rust-stable SDK extension matching the KDE SDK base, run from the repository root. Use the test environment's normal package manager and trusted Flatpak remote for missing tools. Check the SDK base with `flatpak info --show-runtime org.kde.Sdk//6.11`. Nothing installs dependencies automatically.

```sh
cd cake
python3 lock-sources.py | cmp - crates.json
flatpak-builder --show-manifest io.github.cakelauncher.Cake.json
flatpak-builder --repo=repo build-dir io.github.cakelauncher.Cake.json
flatpak build-bundle repo Cake.flatpak io.github.cakelauncher.Cake
```

For a CLI-only install use the Freedesktop Platform and SDK 25.08 and org.freedesktop.Sdk.Extension.rust-stable//25.08. Use these commands from cake/ instead of the KDE build.

```sh
python3 lock-sources.py | cmp - crates.json
flatpak-builder --show-manifest io.github.cakelauncher.CakeCLI.json
flatpak-builder --repo=cli-repo cli-build io.github.cakelauncher.CakeCLI.json
flatpak build-bundle cli-repo CakeCLI.flatpak io.github.cakelauncher.CakeCLI
```

On a disposable target install CakeCLI.flatpak as below and replace `flatpak run --command=cake io.github.cakelauncher.Cake` with `flatpak run io.github.cakelauncher.CakeCLI`. Skip the UI step. The CLI package uses no Qt or display socket. The two app IDs intentionally have separate catalogs, grants, locks and saves. Reimport the original JSON and select the executable separately in each. Avoid launching the same app across catalogs. Use the GUI package for a file chooser. CLI paths must already be accessible inside its sandbox.

Use new build and repository directories. The builder downloads checksummed crates, then Cargo builds frozen from the local vendor directory. The GUI manifest packages only named files. It grants Wayland access, with no home, network, host spawn, library or device grants. No X11 fallback. The Qt shell uses the system file chooser through Qt's desktop portal integration. If the portal is unavailable or access expires, restore the desktop portal and select the file again under a new ID. Cake never widens a grant. A portal document may disallow execution.

For a clean install test **only on an approved disposable target**, install the local bundle in that test account and exercise both entry points. Repeat on a second distro. Check that selecting and reopening a benign executable works after restart and that two Run clicks cannot start two copies.

```sh
flatpak install --user ./Cake.flatpak
flatpak run --command=cake io.github.cakelauncher.Cake preview /app/share/cake/demo.json
flatpak run --command=cake io.github.cakelauncher.Cake import /app/share/cake/demo.json --approve
flatpak run --command=cake io.github.cakelauncher.Cake build sample
flatpak run --command=cake io.github.cakelauncher.Cake run sample
flatpak run io.github.cakelauncher.Cake
```

For development tests without installing anything, use Rust/Cargo 1.85.1 or compatible, Python 3.11+, and optionally Qt 6 Widgets development headers, pkg-config and C++17. The CLI and MCP have no Qt dependency. Run in a test environment with no unrelated data. A direct development binary lacks Flatpak confinement.

```sh
cd cake
cargo test --locked
cargo build --locked
python3 test.py target/debug/cake
sh compile-ui target/debug/cake-ui
QT_QPA_PLATFORM=offscreen target/debug/cake-ui --smoke-test
```

## Create and share a recipe

Share only a small UTF-8 JSON file like [demo.json](demo.json). Version 1 accepts up to 16 KiB. Use 1–64 lowercase ASCII letters, digits and hyphens for the ID, beginning with a letter or digit. The only resource is the private saves directory. Demo seconds (0–60) and exit code (0–125) default to zero. Omit them for other backends. Unknown fields, arbitrary arguments, paths and scripts are rejected.

```json
{"version":1,"id":"my-app","backend":"native","resources":["saves"]}
```

In Qt choose Import, review the recipe and your selection, confirm registration, then build and Run separately. Use status for the last exit code and current lock. In the CLI use `cake preview FILE`, then `cake import FILE --approve` followed by the owner selection below. Review the same unchanged input. Use `cake list`, `cake inspect ID`, `cake build ID`, `cake run ID`, `cake status ID` and `cake stop ID`. Stop force-kills the managed process group and can lose unsaved work. Run forwards stdout, stderr and normal exit codes. Code 137 indicates forced stop and 128 denotes other signal exits.

| Backend | Selection after --approve | Behavior |
| --- | --- | --- |
| demo | none | Bundled program writes saves/demo.txt |
| native | one trusted executable ELF file | Records the path and calculates SHA-256 locally. Run checks it again. Use a new ID for changes. |
| bottles | trusted EXE and dedicated lowercase bottle name | Needs visible [bottles-cli](https://docs.usebottles.com/advanced/cli) and an owner-prepared test bottle. Otherwise use Run Executable inside Bottles. |
| lutris | existing positive numeric entry ID | Register the app in [Lutris](https://lutris.net/downloads/) first. Cake constructs `lutris:rungameid/ID` (32-bit). |
| steam | existing positive numeric game ID | Select an existing entry in [Steam](https://store.steampowered.com/about/). Cake constructs `steam://rungameid/ID` (64-bit). |

Use `cake diagnostics` to see executable visibility and system Flatpak directory hints. Invisible means unknown, especially for per-user installations. Local CLI visibility does not prove a desktop handler exists. For [Bottles](https://usebottles.com/), the local adapter uses only the fixed bottles-cli integration. A native development binary operates outside Flatpak confinement. Use a dedicated bottle. Status and stop track only Cake's adapter process if the app detaches.

### Desktop handoff

To share an external recipe, change the example backend to steam or lutris and give it a fresh ID. Share only the JSON. Leave out entry numbers, paths, credentials and launch options. Check the selected entry and desktop handler yourself. Use the Qt registration prompt or append the decimal entry number to the local import command. Older Steam guidance profiles without a selection require a new ID.

Build checks the Flatpak runtime's xdg-open and probes the OpenURI portal via gdbus. It creates local save storage without configuring the external app. Restore a missing [desktop portal](https://github.com/flatpak/xdg-desktop-portal) and matching desktop backend through your distribution, then sign in again. Set the default handler for the corresponding scheme in desktop settings. If unavailable, open the entry manually. Cake never starts a native URI helper outside Flatpak.

Run may prompt. An accepted handoff means the runtime helper returned success. The desktop may still decline or lack a handler. Status reports the last handoff and unknown running state. Check the launcher before retrying and stop there. Only simultaneous requests are locked. Cake cannot prevent duplicate external launches. Never point an entry back to its own Cake handoff.

For an ordinary runnable profile in native Steam, manually add the local Flatpak executable as a non-Steam game. Set launch options to `run --command=cake io.github.cakelauncher.Cake run sample`, replacing sample with the validated profile ID. Do not enable a compatibility tool for this Linux command. If Steam cannot access Flatpak, use Cake directly. No library files are edited by Cake.

Profiles live below XDG_DATA_HOME/cake-launcher (default ~/.local/share/cake-launcher). Build reuses saves without initializing Wine. Native children receive the profile as working directory and HOME. Separate directories prevent accidental collisions but provide no security boundary between mutually untrusted apps. Only run trusted programs. Removing the development files leaves the legacy install alone. Preserve any wanted saves before retiring test data.

## Agent workflow

Start a fixed `cake mcp` process (Flatpak command override as above). Give clients access only to its stdio, never a shell or profile directory. One JSON-RPC request per line, maximum 64 KiB, protocol 2025-06-18. Initialize, then use tools/list for v1 input schemas. list and diagnostics take no arguments. validate accepts recipe JSON **text** under recipe. preview, inspect and status accept id. Send validation results to the owner for local import. Paths and commands cannot be registered through MCP.

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"status","arguments":{"id":"sample"}}}
```

For build, launch or stop the owner first runs `cake grant ACTION ID` locally or uses Grant MCP action in Qt. One matching operation can consume the grant within five minutes, including a failed attempt. Grants apply to any connected client sharing this catalog, so use only one trusted client. External launch returns the handoff receipt directly. For managed processes MCP launch runs a separate supervisor with output suppressed. Poll status for completion. MCP diagnostics includes source tool availability and sandbox limits. No source paths or fetch/build tools are exposed. In Qt use Verify source for offline source-preview only.

## Independently approved source snapshots

Only single-file, standard-library Rust programs are supported. In a separate development environment with curl, use `cake source-info URL` on a public GitHub blob URL containing a full 40-hex commit and a .rs filename. This queries raw file headers. Independently verify the revision and obtain a trusted lowercase SHA-256. Headers alone establish no trust. Use `cake source-fetch URL SHA256 --approve` to download at most 1 MiB to private storage without executing it. Review the source. A locally supplied file can also be checked offline. The URL for a manually supplied snapshot is owner-provided provenance.

Run `cake source-preview URL FILE SHA256` then, only after review, `cake source-build URL FILE SHA256 --approve`. The latter needs /usr/bin/bwrap, /usr/bin/rustc, GCC and enabled user namespaces on a compatible Linux development system. It compiles in a fresh offline namespace with read-only /usr and source, temporary scratch and a dedicated output directory. No Cargo build scripts, dependency installs or automatic launch. Failed build directories are retained for inspection. Use a fresh test catalog to retry. Network requests and compilation are disabled in the Flatpak runtime. Use the owner-reviewed output via the file picker.

## Release status

See [licensing scope and dependency inventory](LICENSING.md) for newly authored Cake code under GPL-3.0-or-later. Existing code, icon and registry packages retain their own terms. Review provenance, dependency licenses, notices, source distribution and sandbox behavior before any release. No signing or publishing is configured.
