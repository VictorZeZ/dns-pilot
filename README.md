# DNS Pilot

    cargo run               # development (use an Administrator terminal to apply DNS)
    cargo build --release   # target/release/dns-pilot.exe (asks for admin itself)
    cargo test

## Layout
- `domain/`   pure types and validation (no OS, no UI)
- `platform/` `DnsBackend` trait, one implementation per OS
- `app/`      state, actions, background worker
- `ui/`       theme, widgets, screen

To add an OS: implement `DnsBackend` in `platform/` and return it from `platform::backend()`.
