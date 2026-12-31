//! The encryption that web hosts ask for. Whether it is the right server is decided by its key
//! inside, as on every other line.

use bloodshare_wire::{Until, web};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, Stream};
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

static CONFIG: LazyLock<Result<Arc<ClientConfig>, String>> = LazyLock::new(|| {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.into(),
    };
    // It lacks post-quantum keys, which others only have with a C compiler. The encryption that
    // keeps sessions secret is the one inside.
    #[allow(deprecated)]
    let ring = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(ring)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
});

/// Goes on with `stream` as a WebSocket, and returns the plain connection inside it. `host` has a
/// port.
pub(crate) fn enter(stream: Arc<TcpStream>, host: &str, encrypted: bool) -> io::Result<TcpStream> {
    let mut limited = Until::patient(&stream);
    if !encrypted {
        web::ask(&mut limited, host)?;
        let halves = (web::Shared(stream.clone()), web::Shared(stream.clone()));
        return web::carry_client(stream, halves.0, halves.1);
    }
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let name = name.trim_matches(['[', ']']).to_owned();
    let name = ServerName::try_from(name).map_err(io::Error::other)?;
    let config = CONFIG.clone().map_err(io::Error::other)?;
    let mut tls = ClientConnection::new(config, name).map_err(io::Error::other)?;
    // Hosts choose the program by this name, and leave out the usual port.
    let called = host.strip_suffix(":443").unwrap_or(host);
    web::ask(&mut Stream::new(&mut tls, &mut limited), called)?;
    tls.set_buffer_limit(None);
    let tls = Arc::new(Mutex::new(tls));
    let reader = Reader(tls.clone(), stream.clone());
    let writer = Writer(tls, stream.clone());
    web::carry_client(stream, reader, writer)
}

type Tls = Arc<Mutex<ClientConnection>>;

fn lock(tls: &Tls) -> MutexGuard<'_, ClientConnection> {
    tls.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reading and writing hold the lock only to encrypt and decrypt, and never while they wait for
/// the network, so that neither waits for the other.
struct Reader(Tls, Arc<TcpStream>);

impl Read for Reader {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let mut sealed = [0; 16 * 1024];
        loop {
            match lock(&self.0).reader().read(to) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                done => return done,
            }
            let n = (&*self.1).read(&mut sealed)?;
            let mut rest = &sealed[..n];
            let mut tls = lock(&self.0);
            // Also with nothing read, as that tells it about the end.
            loop {
                tls.read_tls(&mut rest)?;
                tls.process_new_packets().map_err(io::Error::other)?;
                if rest.is_empty() {
                    break;
                }
            }
        }
    }
}

struct Writer(Tls, Arc<TcpStream>);

impl Write for Writer {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        let mut sealed = Vec::new();
        let mut tls = lock(&self.0);
        tls.writer().write_all(from)?;
        while tls.wants_write() {
            tls.write_tls(&mut sealed)?;
        }
        drop(tls);
        (&*self.1).write_all(&sealed)?;
        Ok(from.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
