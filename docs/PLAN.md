# Bloodshare

A native remote-desktop app. Original name, code and wire protocol, and the look of BloodLust. AnyDesk's public
documentation is the checklist for features only; nothing is taken from its program, and the two
do not interoperate.

## Parts

| Part | Written in | Job |
|---|---|---|
| `core/` | Blood | Rules and state: sessions, permissions, address book, settings. No network access. |
| `crates/app/` | Rust, Rune | Windows, pages, session view |
| `crates/bloodlust-art/`, `assets/` | Rust, Rune | The look, from BloodLust |
| `crates/host/` | Rust | Screen capture, video codec, input, clipboard, audio, files, printing, service |
| `crates/session/` | Rust | One session: the side that is seen, the side that looks, and the link to the rules in `core/` |
| `crates/wire/` | Rust | Protocol types, encryption, direct and relayed connections |
| `crates/server/` | Rust | ID registry, rendezvous and relay, hosted by the owner |

## Rules that do not bend

- Traffic is encrypted end to end. The relay carries bytes it cannot read.
- Each device has a key pair. An ID is bound to its key, and a changed key is shown as a warning.
- Nobody gets in without an accepted request or the unattended password. That is off by default,
  stored only as a salted slow hash, and limited in how often it may be tried.
- The person at the controlled computer always sees that a session is open and can end it.
- Every permission is checked on the controlled computer, never only in the viewer.
- Everything that arrives from the network has a size limit and is validated.

## Order of work

1. Toolchain, and a measured test: live 1080p frames in a Rune window.
   Done 2026-12-30 on an i5-6300U with HD Graphics 520 and a 1366x768 screen, in a 960x540 window:
   1080p frames sent at 60/s, 52/s drawn, half of them within 27 ms and 95% within 42 ms. Live
   capture of the 1366x768 screen: 42/s drawn. No encoding or network in either.
   Repeat with `cargo run --release --example video_probe -- synthetic` or `-- capture`.
2. LAN session: capture, video, mouse, keyboard, accept prompt, encryption.
   Built 2026-12-30. Two copies on one computer were run against each other, looking only.
   Still to do: a session between two computers, and real mouse and keyboard control in it.
   Time for one 1366x768 picture on the i5-6300U, half of them within: capture 4 ms, encode 5 ms,
   encrypt and decrypt 0.1 ms, decode 7 ms (`cargo run --release -p bloodshare-host --example pipeline`).
3. Server: IDs, rendezvous, direct connection, relay fallback.
   Built 2026-12-30; `docs/SERVER.md` says how to host it. Two computers in one network connect
   directly, all others through the server. Tried on one computer only; the server's code is
   checked for Linux but has not run there.
   Still to do: a direct way between different networks (UDP hole punching), which would save the
   server's traffic.
4. Access: unattended password, two-factor, permission profiles, access list.
   Built 2026-12-30. The password is stored as salted Argon2id, inside a file that only this
   Windows user can read. Five wrong tries are free, then the wait grows from one to five minutes;
   computers on the list count apart from strangers. The code follows RFC 6238 and opens once.
   There are two profiles, looking and full control. Named profiles come with step 5, which
   brings more kinds of permission. It works while Bloodshare runs and somebody is signed in to
   Windows; the service of step 7 lifts that.
5. Session tools: clipboard, file manager, chat, several monitors, quality settings, audio.
   Built 2026-12-30. Mouse and keyboard, clipboard, sound and files are allowed one by one, also
   while a session is open, and the controlled computer checks each message against that. The
   clipboard carries text, pictures as PNG up to 32 MB, and files and folders up to 256 MB, and what
   a password manager marks as private stays. Copied files go over at once into the temporary
   folder, where the last ones stay, and need the permission for files too. Files go
   both ways; a file never takes the place of another, and it
   has the ending `.part` until it is whole. Only paths on drives can be opened, because Windows
   would send the person's name and password hash to a network path. Sound goes as IMA ADPCM at
   384 kbit/s. Four pictures at most are under way, so a slow connection shows fewer pictures
   rather than old ones. The session protocol is version 3.
6. More tools: recording, whiteboard, screenshot, system information, TCP tunnels, switch sides,
   lock, restart, privacy screen, wake on LAN. *Built.* Whole folders go both ways, and files on
   the other computer can be renamed, deleted (to its recycle bin) and put in new folders.
   Recordings have pictures only, no sound. A tunnel listens on this computer only. The privacy
   screen needs Windows 10 version 2004, and Escape on the keyboard there always opens it. "Let
   them control" leaves out tunnels and the privacy screen, which are allowed one by one.
   Whether recording is allowed can only bind an unchanged Bloodshare on the other side.
   After a restart Bloodshare starts once somebody has signed in there, and the viewer connects
   again by hand.
   From here on, messages between computers are only added at the end, and unknown ones are
   skipped, so that different versions can talk to each other.
   Moved to step 7, as they need its service: Ctrl+Alt+Del, elevation, and reconnecting before
   anybody has signed in. Remote printing needs a printer driver and is open.
7. Around it: address book, recent sessions, LAN discovery, aliases, command line, service with
   Ctrl+Alt+Del and elevation, installer, updates.
   Built 2026-12-30. The installation and the service have run on a second computer. Ctrl+Alt+Del,
   elevation and updates have not been tried. To try there: sign out, connect with
   the password, sign in, answer an administrator prompt, restart, update, remove.
   - `bloodshare --install` puts the program and `bloodshare_core.dll` into Program Files. The
     service keeps one agent, as the system, in the session at the screen. The agent takes the
     sessions; the window only talks to it over a pipe on which each side checks the other. The
     agent opens the window when somebody wants in or is in and no window is open.
   - The settings are then for the whole computer, and only an administrator can change them.
     Anybody at the screen can accept a guest. Such a guest gets no more than that person has: the
     window that accepted moves the mouse and keyboard, so Windows bars administrator prompts and
     programs. Only a guest with the password, or accepted by a window that runs as administrator,
     gets those, the sign-in page and Ctrl+Alt+Del. Otherwise any program here could let itself in
     and answer the prompts.
   - A guest gets at files only with the rights of the person who is signed in, and at none when
     nobody is. A session ends when that person signs out or another one gets the screen. Remote
     Desktop sessions are not served.
   - An installed Bloodshare has two keys: that of the computer, and that of each person who looks
     at others. Each side tells the other its second key, for switching sides.
   - The search in the network asks by UDP on port 47820. Names in the answers are only claims. A
     computer can hide.
   - Aliases are kept by the server, one for each computer. The names in the list of computers are
     only for the person who gave them.
   - A new version comes from the server and counts only with the signature of the release key,
     which is built into the program and is not on the server. A person has to agree to it. Without
     a release key at build time there are no updates.
   - After "Restart" the viewer calls again until the computer is back. The password has to be
     typed again.
   - The server also speaks WebSocket, so that a web host can run it. Its key can come from the
     environment, and new IDs are worked out from it and the key of the computer, so that nothing
     is lost with the disk. To do: a direct way between two networks (hole punching), so that
     sessions do not use up the traffic of the web host.
8. Other systems: Linux and macOS, then Android and iOS.

## Look

Since 2026-12-31 the look is that of BloodLust itself, at the owner's wish: its frame, buttons,
switches, fields, dialogs, orb, blades, themes and movements. They are in `crates/bloodlust-art` and
`assets/`, whose README says where they come from and what was changed. BloodLust is under GPL-3.0, so
Bloodshare is too. Before that, Bloodshare had pictures of its own.

- The mouse pointer stays that of the system.
- The orb stands for this computer. It is dark without an ID, rises when somebody asks to come in, and
  is full while somebody is in. It moves only in a window that has the focus.
- Files on their way are blades that fill.
- Five themes, or that of the system. Movement can be full, calm or off, and the size 75 to 200 %.
  "Plain words" shows the usual names of the pages.
- Under 720 points the pages are chosen at the foot of the window, and under 900 at the side by their
  signs alone.
- The icon of the program is Bloodshare's own.
- Type: Grenze Gotisch, Alegreya and Alegreya Sans, all under the SIL Open Font License.
