# Cake Launcher 0.1.0 preview

A standalone Rust launcher for Linux, with a CLI and optional Qt 6 dashboard distributed as separate Flatpaks. This is not an update of the legacy Python Cask application. Recipes are small data files and do not install or execute commands on import.

See [the operator and agent guide](cake/README.md), [license scope](cake/LICENSING.md), and [third-party notices](third-party/). The supplied demo is the only bundled runnable example. Game files, existing launchers and user app data are not included.

## Preview scope

The x86-64 GUI and CLI bundles were installed in an isolated Debian 13 Flatpak environment. Their bundled demo ran, and the Qt variant passed an offscreen startup check. Cross-distro, real desktop portal and actual third-party launcher integration are not verified. A portal receipt does not establish a target process is running. Native Bottles use and any missing handlers are covered in the operator guide. New Cake source is GPL-3.0-or-later; dependencies retain their upstream licenses.
