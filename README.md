# Bloodshare

A native remote-desktop app for Windows, with a server you host yourself. See and control another
computer, end-to-end encrypted, directly in one network or through your server.

**Early version.** Sessions between two computers and installing it as a service have been tried.
Signing in with the password, administrator prompts, Ctrl+Alt+Del and updates have not. See [the
plan](docs/PLAN.md) for what is built and what is open.

## What it does

- Screen, mouse, the whole keyboard and sound, with several monitors
- Clipboard for text, pictures and files, both ways
- Files and whole folders both ways, chat, whiteboard, screenshots and recording (without sound)
- Access by accepting a request, or by an unattended password with optional two-factor codes
- Permissions one by one, checked on the controlled computer
- TCP tunnels, privacy screen, switching sides, lock, restart and wake on LAN
- Address book, recent sessions, search in the network and names for computers
- Five themes, with as much or as little movement as you like

## Get it

1. Download the Windows zip from [Releases](https://github.com/rpxexe/bloodshare/releases).
2. Unpack it, and keep `bloodshare.exe` and `bloodshare_core.dll` in the same folder.
3. Start `bloodshare.exe`. The programs are not code-signed, so Windows may show a warning.

Every computer then gets an ID from the Bloodshare server, and others reach it by that ID. That
server is small and free, so it can be used up for the rest of a month. Computers in one network
also reach each other without it. To use your own, [host it](docs/SERVER.md), remove the server that
is set under "Server" in The Keep, and paste the line of yours on every computer.

`bloodshare --install` installs it for the whole computer and needs an administrator.
`bloodshare --help` lists the other commands.

## Build it

You need Windows, [Rust](https://rustup.rs) with the MSVC build tools, and the `blood` toolchain
0.0.25 on the `PATH`. `rust-toolchain.toml` picks the version of Rust.

    cargo build --release -p bloodshare
    cargo test --workspace

The program and its library are then in `target/release`. The server alone needs only Rust:

    cargo build --release -p bloodshare-server

## Safety

- Traffic is encrypted between the two computers. The server cannot read sessions, but it sees
  which IDs and network addresses connect, and when.
- The unattended password is off by default.
- The person at the controlled computer always sees that a session is open and can end it.

Only connect to computers whose owner has agreed to it.

## License

[GPL-3.0](LICENSE). The look comes from [BloodLust](https://github.com/yappologistic/BloodLust), by its
authors and under the same license; [its folder](crates/bloodlust-art/README.md) says what was changed.
The fonts Alegreya, Alegreya Sans and Grenze Gotisch are under the SIL Open Font License, whose texts
are in `assets/fonts`.
