# Cake Launcher licensing boundary

The newly authored standalone Cake Launcher code in this directory is free software under the GNU General Public License, version 3 or (at your option) any later version. See [COPYING](COPYING). It comes without any warranty, including merchantability or fitness for a particular purpose. Credit the Cake Launcher contributors and retain authorship and copyright notices from the source history.

This statement covers original Cake contributions to the Rust engine, demo, Qt frontend, tests and build scripts only. It does not change the terms of the parent Python Cask repository, pre-existing contributions, imported recipes, selected applications, the provided icon or third-party software. Confirm rights and attribution for the icon and any pre-existing material before redistribution.

## Registry inventory

The following declared licenses come from the Cargo.toml files of all 21 registry archives verified against Cargo.lock, including build dependencies. Keep upstream notices with each corresponding source. The version_check manifest uses the older slash spelling for alternatives.

| Declared terms | Packages |
| --- | --- |
| MIT OR Apache-2.0 | block-buffer 0.10.4, cfg-if 1.0.5, cpufeatures 0.2.17, crypto-common 0.1.7, digest 0.10.7, itoa 1.0.19, libc 0.2.192, proc-macro2 1.0.107, quote 1.0.47, serde 1.0.230, serde_core 1.0.230, serde_derive 1.0.230, serde_json 1.0.157, sha2 0.10.9, syn 3.0.10, typenum 1.20.1, version_check 0.9.5 |
| MIT | generic-array 0.14.7, zmij 1.0.23 |
| Unlicense OR MIT | memchr 2.8.4 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | unicode-ident 1.0.27, including LICENSE-UNICODE |

Qt 6 Core, Gui and Widgets are dynamically linked from the KDE runtime for the GUI only. KDE and Freedesktop runtime components, Rust standard library and SDK tools retain upstream terms. Bottles, Steam and Lutris are external applications. Before distribution review the actual binary and runtime versions, collect corresponding source, copyright and license notices including Unicode data, and check applicable Qt linking and redistribution requirements. This inventory alone does not establish release readiness.
