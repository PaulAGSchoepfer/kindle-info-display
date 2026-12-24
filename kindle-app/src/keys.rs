//! Reads the buttons of a Kindle 4 directly. The Kindle's own `waitforkey` listens for one key at a
//! time, so keys pressed while a picture is being drawn would be lost.
use std::{
    fs::File,
    io::{stdout, Read, Write},
    process::exit,
    thread,
};

/// Buttons, and the five-way pad with its arrows.
const DEVICES: [&str; 2] = ["/dev/input/event0", "/dev/input/event1"];

#[cfg(target_os = "linux")]
fn grab(f: &File) {
    use std::os::fd::AsRawFd;
    extern "C" {
        fn ioctl(fd: i32, request: i32, ...) -> i32;
    }
    // EVIOCGRAB: while this program runs, the paused Kindle software does not collect our key
    // presses and act on them later. Linux undoes it when the program ends.
    if unsafe { ioctl(f.as_raw_fd(), 0x4004_4590, 1i32) } != 0 {
        eprintln!("could not reserve the buttons");
    }
}

#[cfg(not(target_os = "linux"))]
fn grab(_: &File) {}

/// Key code of a press, from one 16-byte event: time (8), type (2), code (2), value (4).
fn press(e: &[u8; 16]) -> Option<u16> {
    let (kind, code) = (u16::from_le_bytes([e[8], e[9]]), u16::from_le_bytes([e[10], e[11]]));
    (kind == 1 && i32::from_le_bytes([e[12], e[13], e[14], e[15]]) == 1).then_some(code)
}

pub fn print() -> ! {
    let mut open = vec![];
    for d in DEVICES {
        match File::open(d) {
            Ok(f) => open.push(f),
            Err(e) => {
                eprintln!("{d}: {e}");
                exit(1)
            }
        }
    }
    let readers: Vec<_> = open
        .into_iter()
        .map(|mut f| {
            grab(&f);
            thread::spawn(move || {
                let mut e = [0; 16];
                while f.read_exact(&mut e).is_ok() {
                    if let Some(code) = press(&e) {
                        // Nobody listens any more: end, which also gives the buttons back.
                        let mut out = stdout().lock();
                        if writeln!(out, "{code}").and_then(|_| out.flush()).is_err() {
                            exit(1);
                        }
                    }
                }
            })
        })
        .collect();
    for r in readers {
        let _ = r.join();
    }
    exit(1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_presses_count() {
        let event = |kind: u8, code: u8, value: u8| [1, 2, 3, 4, 5, 6, 7, 8, kind, 0, code, 0, value, 0, 0, 0];
        assert_eq!(super::press(&event(1, 108, 1)), Some(108));
        for other in [event(1, 108, 0), event(1, 108, 2), event(0, 0, 0), event(4, 4, 1)] {
            assert_eq!(super::press(&other), None);
        }
    }
}
