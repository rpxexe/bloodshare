use bloodshare_server::Server;
use bloodshare_wire::{Identity, PeerKey, SERVER_PORT};
use std::error::Error;
use std::net::TcpListener;
use std::path::PathBuf;

const USAGE: &str = "\
usage: bloodshare-server [--listen ADDRESS:PORT] [--data FOLDER] [--proxy-header NAME]
       bloodshare-server --new-key     print a key for BLOODSHARE_SERVER_KEY

--proxy-header is for a server behind a web host: the header in which the host says who is calling.
On Render it is set already, and so is the port.";

const KEY: &str = "BLOODSHARE_SERVER_KEY";
/// Render has Cloudflare in front, which replaces this header when a caller sends one.
const RENDER_HEADER: &str = "CF-Connecting-IP";

fn main() -> Result<(), Box<dyn Error>> {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let on_render = set("RENDER").is_some();
    let port = set("PORT").or(on_render.then(|| "10000".into()));
    let mut listen = format!("0.0.0.0:{}", port.unwrap_or(SERVER_PORT.to_string()));
    let mut data = PathBuf::from("bloodshare-data");
    let mut proxy = on_render.then(|| RENDER_HEADER.to_owned());
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match (word.as_str(), words.next()) {
            ("--listen", Some(v)) => listen = v,
            ("--data", Some(v)) => data = v.into(),
            ("--proxy-header", Some(v)) => proxy = Some(v),
            ("--new-key", None) => {
                let me = Identity::generate()?;
                println!("{}{}", PeerKey(*me.private()).hex(), me.public().hex());
                return Ok(());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let me = set(KEY).map(|k| read_key(&k)).transpose()?;
    if on_render && me.is_none() {
        // Its disk is emptied at every start, and with a new key nobody would come in any more.
        return Err(format!("set {KEY} to what `bloodshare-server --new-key` prints").into());
    }
    let server = Server::open(&data, me, proxy)?;
    let listener = TcpListener::bind(&listen).map_err(|e| format!("{listen}: {e}"))?;
    let port = listener.local_addr()?.port();
    println!("Listening on {listen}, data in {}", data.display());
    let key = server.key().hex();
    if let Some(name) = set("RENDER_EXTERNAL_HOSTNAME") {
        println!("Paste this into Bloodshare:\nwss://{name}#{key}");
    } else {
        println!("Paste this into Bloodshare, with the name or address of this server in front:");
        println!("YOUR-SERVER:{port}#{key}");
    }
    server.run(&listener);
    Ok(())
}

/// The secret half and then the public one. Nothing of it goes into the message.
fn read_key(text: &str) -> Result<Identity, String> {
    let halves = text.trim().split_at_checked(64);
    let halves = halves.and_then(|(a, b)| Some((PeerKey::from_hex(a)?, PeerKey::from_hex(b)?)));
    let (private, public) =
        halves.ok_or_else(|| format!("{KEY} is not what `--new-key` prints"))?;
    Identity::from_parts(&private.0, &public.0).map_err(|e| e.to_string())
}
