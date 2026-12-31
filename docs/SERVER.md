# Hosting the server

The server gives each computer an ID, helps computers find each other, and passes a session on when
the two are not in the same network. Sessions are encrypted between the two computers, so the
server cannot read them. It does see which IDs and network addresses connect, and when.

## Start it

Build it on the machine that will run it. It needs Rust and nothing from Windows or Rune:

    cargo build --release -p bloodshare-server
    ./target/release/bloodshare-server --data /var/lib/bloodshare

It prints a line such as `YOUR-SERVER:47821#1fc1e0…`. Put the public name or address of the server
in place of `YOUR-SERVER`, and paste the line under "Server" in Bloodshare on every computer.

- Open TCP port 47821 in the firewall. `--listen 0.0.0.0:443` chooses another address or port.
- A session through the server uses its traffic twice, in and out: about 5 Mbit/s each way for a
  1366x768 screen that keeps changing, and 9 for 1920x1080.

## On Render, for free

Not tried on Render itself yet. The server speaks WebSocket on the same port as its own protocol, so
a web host can run it. `Dockerfile` and `render.yaml` are ready for [Render](https://render.com).

1. Make a key: `bloodshare-server --new-key`. Keep a copy in a safe place, and give it to nobody:
   whoever has it can pose as your server.
2. At Render, choose New, Blueprint, and this repository. When it asks for `BLOODSHARE_SERVER_KEY`,
   paste the key.
3. The log then shows a line `wss://YOUR-NAME.onrender.com#…`. Paste it under "Server" in Bloodshare
   on every computer. It needs a version later than 0.2.0.

What to know about the free plan:

- It has 750 hours a month for all your services together, enough for one that is always awake.
- It sleeps after 15 minutes without traffic, and takes about a minute to wake up. A computer that
  is online keeps it awake. So does an uptime service that asks for `/health` every 10 minutes.
- It has 5 GB of outgoing traffic a month. A session between two networks goes through the server
  and takes about 2 GB an hour. Sessions in one network, or by address, take nothing.
- When hours or traffic run out and there is no card, Render stops the server until next month.
- The disk is emptied at every start. The key is in the settings, IDs are worked out from it, and
  computers ask for their names again. Somebody else can take the name of a computer that is
  offline then. New versions cannot be handed out from there.

At another web host, set `PORT` and `BLOODSHARE_SERVER_KEY`, and give `--proxy-header` the header in
which the host names the caller. The host must replace that header when a caller sends one.

## Without a rented server

The server can run on a computer at home that stays on. With [Tailscale](https://tailscale.com) on
that computer and on all others, no port has to be opened. On Windows, with the server from the
release zip and the Tailscale address of that computer:

    bloodshare-server.exe --listen 100.x.y.z:47821 --data C:\bloodshare-data

Paste the printed line with that address in place of `YOUR-SERVER`. While the server is off, the
computers can still be reached by address.

## Look after the data folder

- `server.key` is what computers recognise the server by. Keep it secret and back it up. If it is
  lost, every computer needs a new server line.
- `ids.txt` says which ID belongs to which key. If it is lost, every computer gets a new ID.
- `aliases.txt` says which name belongs to which ID. The first who asks for a name gets it. To take
  one back, stop the server and delete its line.
- `release` is the newest Bloodshare, for those who have an older one. It may be missing.

## Hand out new versions

The programs take a new version only with the signature of your release key, so somebody who breaks
into the server cannot put a program on your computers. Whoever has that key can: keep it on another
machine, with a copy in a safe place. A program knows its key from when it was built, so a lost key
means installing by hand once more.

1. Once, make the key: `cargo run --release -p bloodshare-server --bin bloodshare-release -- new-key release.key`.
   It prints a line `BLOODSHARE_RELEASE_KEY=…`.
2. Raise `version` in `Cargo.toml`, and build with that line in the environment:
   `cargo build --release -p bloodshare`.
3. Sign it: `bloodshare-release sign release.key 0.2.0 bloodshare.exe bloodshare_core.dll release`.
   The version must be the one in `Cargo.toml`.
4. Copy the file `release` into the server's data folder under another name, and then rename it, so
   that nobody gets half of it. The server need not be restarted.

Bloodshare asks when it starts and once a day, and shows a button.

## Limits

One network may hold 64 lines open, start 120 a minute, make 30 calls a minute and get 20 new IDs
an hour, and fetch 60 new versions an hour. The server holds 4096 lines in all. Anyone who can reach the server can get an ID; to be
let in to a computer, they still need the person there to accept, or that computer's password if
it has one.
