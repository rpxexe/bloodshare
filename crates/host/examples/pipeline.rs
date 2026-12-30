//! Times each step from this computer's screen to a picture on the other side, without network:
//! capture, encode, encrypt, decrypt, decode. Runs for 15 seconds and keeps nothing.

use bloodshare_host::{Decoder, Encoder, Picture, Screen};
use bloodshare_wire::{Identity, Message, Purpose, accept, connect};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let host = std::thread::spawn(move || {
        accept(
            &mut listener.accept().unwrap().0,
            &Identity::generate().unwrap(),
            Purpose::Session,
        )
        .unwrap()
    });
    let mut viewer = connect(
        &mut TcpStream::connect(address)?,
        &Identity::generate()?,
        Purpose::Session,
    )?;
    let mut host = host.join().unwrap();

    let mut screen = Screen::open(0, false)?;
    let mut picture = Picture::default();
    while !screen.next(Duration::from_millis(500), &mut picture)? {}
    let (w, h) = (picture.width, picture.height);
    let mut encoder = Encoder::new(w, h, 30, 8_000_000)?;
    let mut decoder = Decoder::new()?;

    let names = ["capture+convert", "encode", "encrypt+decrypt", "decode"];
    let mut times: [Vec<f64>; 4] = Default::default();
    let (mut bytes, mut shown, mut line) = (0, 0, Vec::new());
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(15) {
        // The wait for a change is not work, so an unchanged screen is encoded again instead.
        let t0 = Instant::now();
        let changed = screen.next(Duration::ZERO, &mut picture)?;
        let t1 = Instant::now();
        let packets = encoder.encode(&picture)?;
        let t2 = Instant::now();
        for p in packets {
            bytes += p.data.len();
            line.clear();
            let video = Message::Video {
                width: w as u16,
                height: h as u16,
                key_frame: p.key_frame,
                data: p.data,
            };
            host.1.send(&mut line, &video)?;
            let Message::Video { data, .. } = viewer.2.receive(&mut &line[..])? else {
                unreachable!()
            };
            let t3 = Instant::now();
            shown += decoder.decode(&data, w, h)?.len();
            times[2].push((t3 - t2).as_secs_f64() * 1000.0);
            times[3].push(t3.elapsed().as_secs_f64() * 1000.0);
        }
        if changed {
            times[0].push((t1 - t0).as_secs_f64() * 1000.0);
        }
        times[1].push((t2 - t1).as_secs_f64() * 1000.0);
        std::thread::sleep(Duration::from_millis(33).saturating_sub(t0.elapsed()));
    }
    println!(
        "{w}x{h}, {} encoded, {shown} decoded, {} kB",
        times[1].len(),
        bytes / 1000
    );
    for (name, mut t) in names.into_iter().zip(times) {
        t.sort_unstable_by(f64::total_cmp);
        let at = |p: f64| {
            t.get((t.len() as f64 * p) as usize)
                .copied()
                .unwrap_or(f64::NAN)
        };
        println!(
            "{name}: ms p50 {:.1} p95 {:.1} ({} samples)",
            at(0.5),
            at(0.95),
            t.len()
        );
    }
    Ok(())
}
