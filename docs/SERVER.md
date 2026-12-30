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

## Look after the data folder

- `server.key` is what computers recognise the server by. Keep it secret and back it up. If it is
  lost, every computer needs a new server line.
- `ids.txt` says which ID belongs to which key. If it is lost, every computer gets a new ID.

## Limits

One network may hold 64 lines open, start 120 a minute, make 30 calls a minute and get 20 new IDs
an hour. The server holds 4096 lines in all. Anyone who can reach the server can get an ID; to be
let in to a computer, they still need the person there to accept, or that computer's password if
it has one.
