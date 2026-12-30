//! Plays a tone far too quiet to hear, and checks that it is heard on the way to the speakers.

use bloodshare_host::{Listener, Speaker, pack, unpack};
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut listener, mut speaker) = (Listener::open()?, Speaker::open()?);
    let tone: Vec<i16> = (0..960)
        .flat_map(|i| [if i / 48 % 2 == 0 { 8 } else { -8 }; 2])
        .collect();
    let (begin, mut heard, mut most) = (Instant::now(), Vec::new(), Duration::ZERO);
    while begin.elapsed() < Duration::from_secs(3) {
        speaker.play(&unpack(&pack(&tone)).ok_or("packing failed")?)?;
        most = most.max(speaker.left()?);
        std::thread::sleep(Duration::from_millis(20));
        listener.next(&mut heard)?;
    }
    let loud = heard.iter().filter(|s| **s != 0).count();
    println!(
        "heard {:.2} s, {} % of it sound, at most {} ms waiting",
        heard.len() as f32 / 96000.0,
        loud * 100 / heard.len().max(1),
        most.as_millis()
    );
    Ok(())
}
