//! In a window station of its own, which has a clipboard of its own: what the person at this
//! computer copied stays as it is.

use bloodshare_host::{Clipboard, Copied, Picture, load_png, save_png};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use windows::Win32::System::StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation};

#[test]
fn what_is_copied_goes_both_ways_once_and_waits_until_it_may_be_shared() {
    // SAFETY: plain calls. The process keeps the station until it ends.
    unsafe {
        let station = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
        SetProcessWindowStation(station).unwrap();
    }
    let long = Duration::from_secs(5);
    let short = Duration::from_millis(900);
    let start = |allowed: bool, also_present: bool| {
        let (send, heard) = mpsc::channel();
        let may = Arc::new(AtomicBool::new(allowed));
        let flag = may.clone();
        let c = Clipboard::start(
            also_present,
            move || flag.load(Ordering::Relaxed),
            move |t| {
                send.send(t).ok();
            },
        );
        (c, heard, may)
    };
    let (one, one_hears, _) = start(true, false);
    let (_two, two_hears, may) = start(false, false);
    let text = Copied::Text("Grüße, 血\r\nline".into());
    one.put(text.clone());
    assert!(two_hears.recv_timeout(short).is_err(), "it may not yet");
    may.store(true, Ordering::Relaxed);
    assert_eq!(two_hears.recv_timeout(long).unwrap(), text);
    assert!(one_hears.recv_timeout(short).is_err(), "it was its own");
    assert!(two_hears.try_recv().is_err());

    let (_late, late_hears, _) = start(true, true);
    assert_eq!(late_hears.recv_timeout(long).unwrap(), text);
    let (_other, other_hears, _) = start(true, false);
    assert!(
        other_hears.recv_timeout(short).is_err(),
        "it was there before"
    );

    // Six pixels wide, so that the rows need filling up, and no two rows alike.
    let mut p = Picture::default();
    let row = |b, g, r| [b, g, r, 255].repeat(6);
    let rows = [
        row(0, 0, 255),
        row(0, 0, 255),
        row(255, 0, 0),
        row(255, 0, 0),
    ]
    .concat();
    p.fill_from_bgra(&rows, 24, 6, 4);
    let path = std::env::temp_dir().join(format!("bloodshare-clip-{}.png", std::process::id()));
    save_png(&p, &path).unwrap();
    let png = std::fs::read(&path).unwrap();
    one.put(Copied::Picture(png.clone()));
    let Copied::Picture(came) = two_hears.recv_timeout(long).unwrap() else {
        panic!("no picture")
    };
    assert_eq!(load_png(&came).unwrap(), load_png(&png).unwrap());
    assert!(one_hears.recv_timeout(short).is_err(), "it was its own");
    one.put(Copied::Picture(b"no picture".to_vec()));

    let files = Copied::Files(vec![path.clone(), "C:\\Ein Ordner 血".into()]);
    one.put(files.clone());
    assert_eq!(two_hears.recv_timeout(long).unwrap(), files);
    assert!(two_hears.try_recv().is_err());
    std::fs::remove_file(path).unwrap();
}
