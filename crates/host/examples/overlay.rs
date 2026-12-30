//! Draws a line on the screen and closes the curtain, for about a second each, and looks at what
//! a guest would see of it.

use bloodshare_host::{Board, Curtain, Picture, Screen};
use std::time::Duration;

fn look(screen: &mut Screen, p: &mut Picture) -> Result<(), Box<dyn std::error::Error>> {
    // Until the last change has come through.
    for _ in 0..12 {
        screen.next(Duration::from_millis(50), p)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut screen, mut p) = (Screen::open(0, false)?, Picture::default());
    look(&mut screen, &mut p)?;
    // How red the middle of the screen is, and how bright all of it.
    let red = |p: &Picture| {
        let at = p.height / 4 * p.width + p.width / 2 / 2 * 2;
        p.chroma[at + 1]
    };
    let bright =
        |p: &Picture| p.luma.iter().map(|y| u64::from(*y)).sum::<u64>() / p.luma.len() as u64;
    println!("before: red {}, bright {}", red(&p), bright(&p));
    let board = Board::open()?;
    board.point(true, 0, 20000, 32768);
    board.point(false, 0, 45000, 32768);
    look(&mut screen, &mut p)?;
    println!("drawn: red {}", red(&p));
    board.clear();
    look(&mut screen, &mut p)?;
    println!("wiped: red {}", red(&p));
    drop(board);
    let (send, opened) = std::sync::mpsc::channel();
    let curtain = Curtain::close(move || {
        send.send(()).ok();
    })?;
    look(&mut screen, &mut p)?;
    println!("behind the curtain: bright {}", bright(&p));
    drop(curtain);
    opened.recv_timeout(Duration::from_secs(2))?;
    println!("curtain gone");
    Ok(())
}
