use bloodshare_server::Server;
use bloodshare_wire::SERVER_PORT;
use std::error::Error;
use std::net::TcpListener;
use std::path::PathBuf;

const USAGE: &str = "usage: bloodshare-server [--listen ADDRESS:PORT] [--data FOLDER]";

fn main() -> Result<(), Box<dyn Error>> {
    let mut listen = format!("0.0.0.0:{SERVER_PORT}");
    let mut data = PathBuf::from("bloodshare-data");
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match (word.as_str(), words.next()) {
            ("--listen", Some(v)) => listen = v,
            ("--data", Some(v)) => data = v.into(),
            _ => return Err(USAGE.into()),
        }
    }
    let server = Server::open(&data)?;
    let listener = TcpListener::bind(&listen).map_err(|e| format!("{listen}: {e}"))?;
    let port = listener.local_addr()?.port();
    println!("Listening on {listen}, data in {}", data.display());
    println!("Paste this into Bloodshare, with the name or address of this server in front:");
    println!("YOUR-SERVER:{port}#{}", server.key().hex());
    server.run(&listener);
    Ok(())
}
