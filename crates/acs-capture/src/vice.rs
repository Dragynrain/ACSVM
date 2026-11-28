// SPDX-License-Identifier: GPL-3.0-or-later

//! Starts VICE's `x64sc` with both remote monitors and connects to them.

use crate::monitor::{Monitor, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Finds `x64sc` from `ACSVM_VICE` (the executable or its folder), else PATH.
pub fn find_x64sc() -> PathBuf {
    let exe = if cfg!(windows) { "x64sc.exe" } else { "x64sc" };
    if let Ok(v) = std::env::var("ACSVM_VICE") {
        let p = PathBuf::from(v);
        if p.is_dir() {
            for cand in [p.join(exe), p.join("bin").join(exe)] {
                if cand.is_file() {
                    return cand;
                }
            }
        }
        return p;
    }
    PathBuf::from(exe)
}

/// The first of the ports this process's VICE may use, set by
/// `run --jobs` for each part (`part_port_base`), so parts never pick
/// the same free port at the same moment. Unset: any free port.
pub const PORT_BASE_ENV: &str = "ACSVM_CAPTURE_PORT_BASE";
/// Ports a part may use from its base.
pub const PORT_SPAN: u16 = 32;

/// Part `k`'s first port (`PORT_BASE_ENV`): blocks of `PORT_SPAN` from
/// 30,000, below the ephemeral ranges Windows and Linux hand out.
pub fn part_port_base(k: usize) -> u16 {
    30_000 + (k as u16 % 512) * PORT_SPAN
}

/// Two distinct free local ports (binary and text monitor): both held open
/// together while chosen, so they can't be the same; from `base`..`base`
/// + `PORT_SPAN` when given, else any the system offers.
fn free_ports(base: Option<u16>) -> std::io::Result<(u16, u16)> {
    let mut held = Vec::new();
    match base {
        Some(b) => {
            for p in b..b.saturating_add(PORT_SPAN) {
                if let Ok(l) = TcpListener::bind(("127.0.0.1", p)) {
                    held.push(l);
                    if held.len() == 2 {
                        break;
                    }
                }
            }
        }
        None => {
            for _ in 0..2 {
                held.push(TcpListener::bind("127.0.0.1:0")?);
            }
        }
    }
    let ports: Vec<u16> = held
        .iter()
        .map(|l| l.local_addr().map(|a| a.port()))
        .collect::<std::io::Result<_>>()?;
    match ports[..] {
        [a, b] if a != b => Ok((a, b)),
        _ => Err(std::io::Error::other(format!(
            "no two free local ports from {}",
            base.map_or("the system".to_string(), |b| b.to_string())
        ))),
    }
}

pub struct Options {
    /// Disk image for drive 8 at start-up, if any.
    pub drive8: Option<PathBuf>,
    /// Autostart that image (boot it), or just attach it.
    pub autostart: bool,
    pub warp: bool,
    /// Show VICE's window (for watching); otherwise it starts minimized.
    pub visible: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            drive8: None,
            autostart: false,
            warp: true,
            visible: false,
        }
    }
}

pub struct Vice {
    child: Child,
    pub mon: Monitor,
    text_port: u16,
}

impl Vice {
    /// Starts VICE and connects to its binary monitor. A VICE that exits
    /// while we connect (its port taken in between) is started again on
    /// new ports, three times at most.
    pub fn start(opts: &Options) -> Result<Vice> {
        let base = std::env::var(PORT_BASE_ENV).ok().and_then(|b| b.parse().ok());
        let mut last = None;
        for _ in 0..3 {
            match Self::start_once(opts, base)? {
                Ok(v) => return Ok(v),
                Err(code) => last = Some(code),
            }
        }
        Err(crate::monitor::Error::Protocol(format!(
            "VICE exited at start-up three times (last {})",
            last.map_or("?".to_string(), |c| c.to_string())
        )))
    }

    /// One start: `Ok(Err(status))` when VICE exited before it could be
    /// used, to try again.
    fn start_once(
        opts: &Options,
        base: Option<u16>,
    ) -> Result<std::result::Result<Vice, std::process::ExitStatus>> {
        let (bin_port, text_port) = free_ports(base)?;
        let mut cmd = Command::new(find_x64sc());
        cmd.args(["-default", "-silent", "+confirmonexit", "+saveres"])
            .args(["-sounddev", "dummy"])
            // VICE 3.10's "joyport set" drives the I/O simulation device
            // (device 37). Only control port 2 gets one: on port 1 its
            // unused lines read low on $DC01 and look like held keys.
            .args(["-controlport2device", "37"])
            .arg("-binarymonitor")
            .arg("-binarymonitoraddress")
            .arg(format!("ip4://127.0.0.1:{bin_port}"))
            .arg("-remotemonitor")
            .arg("-remotemonitoraddress")
            .arg(format!("ip4://127.0.0.1:{text_port}"));
        if opts.warp {
            cmd.arg("-warp");
        }
        if !opts.visible {
            cmd.arg("-minimized");
        }
        if let Some(d) = &opts.drive8 {
            if opts.autostart {
                cmd.arg("-autostart").arg(d);
            } else {
                cmd.arg("-8").arg(d);
            }
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = cmd.spawn()?;
        let deadline = Instant::now() + Duration::from_secs(20);
        let addr = format!("127.0.0.1:{bin_port}");
        let mon = loop {
            if let Ok(Some(status)) = child.try_wait() {
                return Ok(Err(status));
            }
            match Monitor::connect(&addr) {
                Ok(m) => break m,
                Err(e) if Instant::now() > deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        let mut v = Vice {
            child,
            mon,
            text_port,
        };
        v.mon.ping()?;
        // Still ours: a VICE that lost its port exits, and what answered
        // was another one.
        if let Ok(Some(status)) = v.child.try_wait() {
            v.mon.dead = true;
            return Ok(Err(status));
        }
        v.release_joysticks()?;
        Ok(Ok(v))
    }

    /// Both joysticks centred, fire up (the I/O simulation lines start low,
    /// which would read as every direction pressed).
    pub fn release_joysticks(&mut self) -> Result<()> {
        self.mon.joystick(1, 0)
    }

    /// Sends one line to the text monitor and returns what it printed.
    /// The text monitor stops the machine while connected, but when it
    /// disconnects the machine runs freely for a host-timed moment before
    /// the binary monitor's next command stops it again (docs/capture.md
    /// 2.4): the program counter moves by an amount that varies from run
    /// to run, so a run that uses this is not exactly reproducible.
    pub fn text_command(&mut self, line: &str) -> Result<String> {
        let mut s = TcpStream::connect(("127.0.0.1", self.text_port))?;
        s.set_read_timeout(Some(Duration::from_millis(1500)))?;
        s.write_all(line.as_bytes())?;
        s.write_all(b"\n")?;
        let mut out = Vec::new();
        let mut r = BufReader::new(s.try_clone()?);
        let mut buf = [0u8; 4096];
        loop {
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(_) => break,
            }
        }
        let _ = r.fill_buf();
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Attaches a disk image to drive 8 (through the text monitor).
    pub fn attach8(&mut self, image: &Path) -> Result<String> {
        let p = image.display().to_string().replace('\\', "/");
        self.text_command(&format!("attach \"{p}\" 8"))
    }
}

impl Drop for Vice {
    fn drop(&mut self) {
        // A dead connection can't carry the quit; a live one gets a short
        // timeout, so a VICE that stopped answering is killed soon.
        if !self.mon.dead {
            let _ = self.mon.set_read_timeout(Duration::from_secs(1));
            let _ = self.mon.quit();
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_ports_are_two_and_distinct() {
        let (a, b) = free_ports(None).unwrap();
        assert_ne!(a, b);
        let base = part_port_base(7);
        let (a, b) = free_ports(Some(base)).unwrap();
        assert_ne!(a, b);
        assert!((base..base + PORT_SPAN).contains(&a) && (base..base + PORT_SPAN).contains(&b));
    }

    #[test]
    fn parts_get_disjoint_port_blocks() {
        assert_eq!(part_port_base(1) - part_port_base(0), PORT_SPAN);
        assert!(part_port_base(511) + PORT_SPAN > part_port_base(511));
    }
}
