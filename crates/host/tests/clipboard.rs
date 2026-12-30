//! In a window station of its own, which has a clipboard of its own: what the person at this
//! computer copied stays as it is.

use bloodshare_host::Clipboard;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use windows::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};

#[test]
fn text_goes_both_ways_once_and_waits_until_it_may_be_shared() {
    // SAFETY: plain calls. The process keeps the station until it ends.
    unsafe {
        let station = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
        SetProcessWindowStation(station).unwrap();
    }
    let long = Duration::from_secs(5);
    let short = Duration::from_millis(900);
    let start = |allowed: bool| {
        let (send, heard) = mpsc::channel();
        let may = Arc::new(AtomicBool::new(allowed));
        let flag = may.clone();
        let c = Clipboard::start(
            move || flag.load(Ordering::Relaxed),
            move |t| {
                send.send(t).ok();
            },
        );
        (c, heard, may)
    };
    let (one, one_hears, _) = start(true);
    let (_two, two_hears, may) = start(false);
    let text = "Grüße, 血\r\nline";
    one.put(text.into());
    assert!(two_hears.recv_timeout(short).is_err(), "it may not yet");
    may.store(true, Ordering::Relaxed);
    assert_eq!(two_hears.recv_timeout(long).unwrap(), text);
    assert!(one_hears.recv_timeout(short).is_err(), "it was its own");
    assert!(two_hears.try_recv().is_err());
}
