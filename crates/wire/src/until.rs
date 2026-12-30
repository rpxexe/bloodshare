use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// For the handshake, and for any one write to a computer that stopped reading.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// A stream that fails at a fixed time, however slowly the other side drips its bytes.
pub struct Until<'a>(pub &'a TcpStream, pub Instant);

impl<'a> Until<'a> {
    /// Until [`PATIENCE`] from now.
    pub fn patient(stream: &'a TcpStream) -> Self {
        Self(stream, Instant::now() + PATIENCE)
    }

    fn left(&self) -> io::Result<Option<Duration>> {
        let left = self.1.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(Some(left))
        }
    }
}

impl Read for Until<'_> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.0.set_read_timeout(self.left()?)?;
        self.0.read(to)
    }
}

impl Write for Until<'_> {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        self.0.set_write_timeout(self.left()?)?;
        self.0.write(from)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
