use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// How often a side that says nothing is looked at again.
const TICK: Duration = Duration::from_secs(5);
/// A person may take a minute to let someone in. After that the host sends twice a second.
const HOST_SILENCE: Duration = Duration::from_secs(90);

/// Passes bytes both ways until one side is gone. The last words of one side still reach the
/// other.
pub(crate) fn pass_on(viewer: &TcpStream, host: &TcpStream) {
    let (to_host, to_viewer) = (AtomicBool::new(false), AtomicBool::new(false));
    thread::scope(|scope| {
        let back = thread::Builder::new()
            .stack_size(crate::STACK)
            .spawn_scoped(scope, || {
                copy(viewer, host, None, &to_host, &to_viewer);
            });
        if back.is_ok() {
            copy(host, viewer, Some(HOST_SILENCE), &to_viewer, &to_host);
        }
    });
}

fn copy(
    mut from: &TcpStream,
    mut to: &TcpStream,
    silence: Option<Duration>,
    done: &AtomicBool,
    other_done: &AtomicBool,
) {
    let mut buffer = vec![0; 64 * 1024];
    let mut heard = Instant::now();
    if from.set_read_timeout(Some(TICK)).is_ok() {
        loop {
            match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    heard = Instant::now();
                    if to.write_all(&buffer[..n]).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    let silent = silence.is_some_and(|s| heard.elapsed() > s);
                    if silent || other_done.load(Ordering::Relaxed) {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    done.store(true, Ordering::Relaxed);
    to.shutdown(Shutdown::Write).ok();
}
