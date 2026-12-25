# DNS Pilot

A small, clean DNS changer written in Rust with [egui](https://github.com/emilk/egui). Windows only for now.

## Features
- Set IPv4 or IPv6 DNS servers (preferred and alternate) per network adapter
- Marks the adapter currently used for internet access
- One-click paste with address validation
- Reset an adapter back to automatic DNS
- Settings stay after the app is closed
- Scanner: tests a list of well-known DNS servers for ping and packet loss, ranks them and
  sets the selected one (IPv4, IPv6 or both)
- Add your own DNS servers to the list
- Light, dark and system themes
- Settings page with update controls and the activity log

## Requirements
- Windows 10 or 11
- Administrator permission (the app asks for it on start)
- To build: Rust 1.85+ with the MSVC toolchain and Windows SDK

## Build
```sh
cargo run                # development
cargo test               # tests
cargo build --release    # target/release/dns-pilot.exe
```

## DNS lists
| List | Source | On update |
|---|---|---|
| Built-in (blue dot) | `assets/dns-list.json`, compiled into the program | Replaced |
| Yours (green dot) | `my-dns.json` beside the installed app | Never touched |

To change the built-in list, edit `assets/dns-list.json` and push.

Ping is the round trip of a real DNS query over UDP port 53, not ICMP.

## Project structure
| Path | Responsibility |
|---|---|
| `src/domain` | Types and validation, no OS or UI code |
| `src/platform` | `DnsBackend` trait and OS implementations |
| `src/app` | State, actions and background worker |
| `src/ui` | Theme, widgets and screens |
| `src/journal.rs` | In-memory activity log |
| `assets` | Icons |

To support another OS, implement `DnsBackend` and return it from `platform::backend()`.

## Install and update
Download the latest `DNSPilot-Setup-x.y.z.exe` from the Releases page and run it.
An existing installation is removed and replaced automatically.

The app can check for a newer release on start (turn this off in **Settings**). Nothing is
downloaded or installed until you ask: **Update** downloads and verifies the installer with a
cancellable progress bar, and **Install** replaces the app and reopens it. **Skip** hides the
header buttons until a newer version appears. Preferences are kept in `settings.json` beside the app.

## Releases
Every push to `main` or `master` runs the tests, builds the installer and publishes a release.
The version is `major.minor` from `Cargo.toml` followed by the build number.
