//! Fetches the translation model, once, when the person asks for it. This is fishy's only connection to the
//! internet. The download is done by the system's own `curl`, so the app itself holds no code that can open
//! an https connection.
use crate::gguf;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub struct Source {
    pub url: &'static str,
    /// The whole published file.
    pub size: u64,
    pub sha256: &'static str,
    /// The text-only copy that `gguf` makes of it, which is what stays on the disk.
    pub file: &'static str,
    pub text_size: u64,
    pub text_sha256: &'static str,
}

/// Google's TranslateGemma 4B (Q4_K_M), as packed in the Ollama library. The address names the content, so it
/// cannot change without failing the check. Everything about the source is here and nowhere else.
pub const GEMMA: Source = Source {
    url: "https://registry.ollama.ai/v2/library/translategemma/blobs/sha256:bdbf939b402e2f88fbe3e918beb777813009335756b4c17be7fe008dfe4815d4",
    size: 3_298_866_368,
    sha256: "bdbf939b402e2f88fbe3e918beb777813009335756b4c17be7fe008dfe4815d4",
    file: "translategemma-4b-it-text-Q4_K_M.gguf",
    text_size: 2_498_468_640,
    text_sha256: "583f7629a46cd82bad61ea4647677774acb25cb8b6c1a0e1181a23f6f143d585",
};
pub const TERMS: &str = "https://gemma.ai/resources/terms/";
pub const POLICY: &str = "https://gemma.ai/resources/prohibited-use/";

/// Left free for everything else on the computer.
const SPARE: u64 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Downloading,
    Checking,
    Preparing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// How many bytes have to be free.
    NoSpace(u64),
    Network,
    /// What arrived is not the published file. It was deleted.
    Damaged,
    Disk,
    Cancelled,
}
impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            ErrorKind::Interrupted => Failure::Cancelled,
            ErrorKind::InvalidData | ErrorKind::UnexpectedEof => Failure::Damaged,
            _ => Failure::Disk,
        }
    }
}

pub(crate) fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn length(file: &Path) -> u64 {
    file.metadata().map_or(0, |m| m.len())
}

/// Hashes everything that is written through it.
struct Hashed<W>(W, Sha256);
impl<W: Write> Write for Hashed<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = self.0.write(b)?;
        self.1.update(&b[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// Runs a program that must not outlive the app, even if the app crashes: a small shell holds a pipe from
/// the app and stops the program when the pipe closes. Ends with the program's own exit code.
pub fn guarded(program: &Path) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(program);
        // CREATE_NO_WINDOW. What ends it together with the app is `tie`.
        c.creation_flags(0x0800_0000).stdin(Stdio::null());
        return c;
    }
    #[cfg(not(windows))]
    {
    let mut c = Command::new("/bin/sh");
    let script = "exec 3<&0; \"$@\" </dev/null 3<&- & p=$!
        { read -r _ <&3; kill $p; sleep 3; kill -9 $p; } 2>/dev/null & r=$!
        exec 3<&-; wait $p; s=$?; kill $r 2>/dev/null; exit $s";
    c.args(["-c", script, "fishy-guard"]).arg(program).stdin(Stdio::piped());
    c
    }
}

/// On Windows a shell cannot guard a program, so the app gives a function here that ties it to the app.
pub static TIE: std::sync::OnceLock<fn(&std::process::Child)> = std::sync::OnceLock::new();
pub fn tie(child: &std::process::Child) {
    if let Some(f) = TIE.get() {
        f(child);
    }
}

/// Downloads, checks and prepares the model in `dir`. A download that was cut short goes on from where it
/// stopped. `free` answers how many bytes are free.
pub fn install(source: &Source, dir: &Path, free: impl Fn(&Path) -> Option<u64>, cancel: &AtomicBool, on: &dyn Fn(Stage, u64)) -> Result<PathBuf, Failure> {
    std::fs::create_dir_all(dir)?;
    let (part, made, done) = (dir.join(format!("{}.download", source.file)), dir.join(format!("{}.part", source.file)), dir.join(source.file));
    let _ = std::fs::remove_file(&made);
    if length(&part) > source.size {
        std::fs::remove_file(&part)?;
    }
    let need = source.size - length(&part) + source.text_size + SPARE;
    if free(dir).is_some_and(|f| f < need) {
        return Err(Failure::NoSpace(need));
    }
    if length(&part) < source.size {
        download(source, &part, cancel, &|n| on(Stage::Downloading, n))?;
    }

    let mut from = File::open(&part)?;
    let (mut hash, mut buf, mut n) = (Sha256::new(), vec![0u8; 1 << 20], 0u64);
    loop {
        let got = from.read(&mut buf)?;
        if got == 0 {
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        hash.update(&buf[..got]);
        n += got as u64;
        on(Stage::Checking, n);
    }
    if hex(hash) != source.sha256 {
        std::fs::remove_file(&part)?;
        return Err(Failure::Damaged);
    }

    from.rewind()?;
    let mut to = Hashed(File::create(&made)?, Sha256::new());
    let result = gguf::text_only(from, &mut to, &mut |n| {
        on(Stage::Preparing, n);
        !cancel.load(Ordering::Relaxed)
    });
    let Hashed(file, hash) = to;
    let result = result.and_then(|()| file.sync_all()).map_err(Failure::from).and_then(|()| if hex(hash) == source.text_sha256 { Ok(()) } else { Err(Failure::Damaged) });
    if let Err(e) = result {
        let _ = std::fs::remove_file(&made);
        return Err(e);
    }
    std::fs::rename(&made, &done)?;
    let _ = std::fs::remove_file(&part);
    Ok(done)
}

fn download(source: &Source, part: &Path, cancel: &AtomicBool, on: &dyn Fn(u64)) -> Result<(), Failure> {
    // Never plain http, also not after a redirect. The tests talk to a server inside the test.
    let only = if cfg!(test) { "=http" } else { "=https" };
    for fresh in [false, true] {
        if fresh {
            let _ = std::fs::remove_file(part);
        }
        // With its whole path, so that no other program of that name is started.
        let curl = if cfg!(windows) { Path::new(&std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\curl.exe") } else { "/usr/bin/curl".into() };
        let mut child = guarded(&curl)
            // First, so that a .curlrc changes nothing.
            .arg("-q")
            .args(["--silent", "--fail", "--location", "--max-redirs", "5", "--proto", only, "--proto-redir", only])
            .args(["--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "60", "--continue-at", "-"])
            .arg("--output")
            .arg(part)
            .arg(source.url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        tie(&child);
        let code = loop {
            if let Some(s) = child.try_wait()? {
                break s.code();
            }
            let n = length(part);
            on(n.min(source.size));
            let stop = cancel.load(Ordering::Relaxed);
            if stop || n > source.size {
                drop(child.stdin.take());
                if cfg!(windows) {
                    let _ = child.kill();
                }
                let _ = child.wait();
                if stop {
                    return Err(Failure::Cancelled);
                }
                std::fs::remove_file(part)?;
                return Err(Failure::Damaged);
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        match code {
            Some(0) if length(part) == source.size => return Ok(()),
            // Complete, but not the published file.
            Some(0) => {
                std::fs::remove_file(part)?;
                return Err(Failure::Damaged);
            }
            // The server cannot continue a file: from the start, once.
            Some(33 | 36) if !fresh => {}
            Some(23) => return Err(Failure::Disk),
            _ => return Err(Failure::Network),
        }
    }
    Err(Failure::Network)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Copy, PartialEq)]
    enum Serve {
        Well,
        /// Stops in the middle of the first answer.
        Cut,
        NoRanges,
        Changed,
        Slow,
        Missing,
    }

    /// A file server in this process. Returns the source and the Range lines it was asked for.
    fn serve(how: Serve) -> (Source, Arc<Mutex<Vec<String>>>) {
        let body = gguf::tests::sample();
        let mut text = Hashed(vec![], Sha256::new());
        gguf::text_only(std::io::Cursor::new(body.clone()), &mut text, &mut |_| true).unwrap();
        let hash = |b: &[u8]| -> &'static str { hex(Sha256::new_with_prefix(b)).leak() };
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let source = Source {
            url: format!("http://127.0.0.1:{}/model", l.local_addr().unwrap().port()).leak(),
            size: body.len() as u64,
            sha256: hash(&body),
            file: "m.gguf",
            text_size: text.0.len() as u64,
            text_sha256: hash(&text.0),
        };
        let asked = Arc::new(Mutex::new(vec![]));
        let log = asked.clone();
        std::thread::spawn(move || {
            for (i, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let (mut req, mut b) = (String::new(), [0u8; 2048]);
                while !req.contains("\r\n\r\n") {
                    let n = s.read(&mut b).unwrap();
                    req.push_str(&String::from_utf8_lossy(&b[..n]));
                }
                let range = req.lines().find_map(|l| l.strip_prefix("Range: bytes=")).unwrap_or("").to_string();
                let from: usize = range.trim_end_matches('-').parse().unwrap_or(0);
                log.lock().unwrap().push(range);
                let mut body = body.clone();
                if how == Serve::Changed {
                    body[300] ^= 1;
                }
                let head = match how {
                    Serve::Missing => "HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                    _ if from > 0 && how != Serve::NoRanges => format!("HTTP/1.1 206 Part\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len() - 1, body.len(), body.len() - from),
                    _ => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()),
                };
                let _ = s.write_all(head.as_bytes());
                let part = if how == Serve::NoRanges { &body[..] } else { &body[from..] };
                match how {
                    Serve::Missing => {}
                    Serve::Cut if i == 0 => drop(s.write_all(&part[..100])),
                    Serve::Slow => {
                        let _ = s.write_all(&part[..50]);
                        std::thread::sleep(Duration::from_secs(20));
                    }
                    _ => drop(s.write_all(part)),
                }
            }
        });
        (source, asked)
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fishy-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn files(d: &Path) -> Vec<String> {
        let mut all: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
    fn go(s: &Source, d: &Path) -> Result<PathBuf, Failure> {
        install(s, d, |_| None, &AtomicBool::new(false), &|_, _| {})
    }

    #[test]
    fn downloads_checks_and_prepares() {
        let (s, _) = serve(Serve::Well);
        let (d, stages) = (folder("well"), Mutex::new(vec![]));
        let got = install(&s, &d, |_| Some(u64::MAX), &AtomicBool::new(false), &|stage, _| {
            let mut all = stages.lock().unwrap();
            if all.last() != Some(&stage) {
                all.push(stage);
            }
        });
        assert_eq!(got, Ok(d.join("m.gguf")));
        assert_eq!(files(&d), ["m.gguf"]);
        assert!(stages.lock().unwrap().ends_with(&[Stage::Checking, Stage::Preparing]));
    }

    #[test]
    fn goes_on_after_a_cut() {
        let (s, asked) = serve(Serve::Cut);
        let d = folder("cut");
        assert_eq!(go(&s, &d), Err(Failure::Network));
        assert_eq!(files(&d), ["m.gguf.download"], "kept for the next time");
        assert!(go(&s, &d).is_ok());
        assert_eq!(*asked.lock().unwrap(), ["", "100-"]);
    }

    #[test]
    fn starts_over_where_a_server_cannot_go_on() {
        let (s, _) = serve(Serve::NoRanges);
        let d = folder("noranges");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("m.gguf.download"), [7; 60]).unwrap();
        assert!(go(&s, &d).is_ok());
    }

    #[test]
    fn a_changed_file_is_never_used() {
        let (s, _) = serve(Serve::Changed);
        let d = folder("changed");
        assert_eq!(go(&s, &d), Err(Failure::Damaged));
        assert!(files(&d).is_empty());
    }

    #[test]
    fn cancel_space_and_no_server() {
        let (s, _) = serve(Serve::Slow);
        let (d, cancel) = (folder("cancel"), AtomicBool::new(false));
        let start = std::time::Instant::now();
        let got = install(&s, &d, |_| None, &cancel, &|_, _| if start.elapsed() > Duration::from_secs(1) { cancel.store(true, Ordering::Relaxed) });
        assert_eq!(got, Err(Failure::Cancelled));
        assert!(start.elapsed() < Duration::from_secs(8) && !files(&d).contains(&"m.gguf".into()));
        std::fs::write(d.join("m.gguf.download"), [0; 50]).unwrap();
        let (s, asked) = serve(Serve::Missing);
        assert_eq!(install(&s, &d, |_| Some(1000), &AtomicBool::new(false), &|_, _| {}), Err(Failure::NoSpace(s.size - 50 + s.text_size + SPARE)));
        assert!(asked.lock().unwrap().is_empty(), "no request without room for the file");
        assert_eq!(go(&s, &d), Err(Failure::Network));
    }

    /// The whole published file, from a server on this computer: stopped by the person, then cut off, then finished.
    /// PANEL_OLLAMA is the file, PANEL_DIR an empty folder with about 7 GB free, where the model stays.
    #[test]
    #[ignore]
    fn the_real_file_from_a_server() {
        let (file, dir) = (std::env::var("PANEL_OLLAMA").unwrap(), PathBuf::from(std::env::var("PANEL_DIR").unwrap()));
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let s = Source { url: format!("http://127.0.0.1:{}/model", l.local_addr().unwrap().port()).leak(), ..GEMMA };
        let asked = Arc::new(Mutex::new(vec![]));
        let log = asked.clone();
        std::thread::spawn(move || {
            for (i, c) in l.incoming().enumerate() {
                let (mut c, mut req, mut b) = (c.unwrap(), String::new(), vec![0u8; 1 << 20]);
                while !req.contains("\r\n\r\n") {
                    let n = c.read(&mut b).unwrap();
                    req.push_str(&String::from_utf8_lossy(&b[..n]));
                }
                let from: u64 = req.lines().find_map(|l| l.strip_prefix("Range: bytes=")?.trim_end_matches('-').parse().ok()).unwrap_or(0);
                log.lock().unwrap().push(from);
                let (status, left) = (if from > 0 { "206 Part" } else { "200 OK" }, GEMMA.size - from);
                let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {left}\r\nConnection: close\r\n\r\n", GEMMA.size - 1, GEMMA.size);
                let mut f = File::open(&file).unwrap();
                f.seek(std::io::SeekFrom::Start(from)).unwrap();
                let most = if i == 1 { 1_000_000_000 } else { left };
                let mut sent = 0;
                while sent < most {
                    let n = f.read(&mut b).unwrap();
                    if n == 0 || c.write_all(&b[..n]).is_err() {
                        break;
                    }
                    sent += n as u64;
                }
            }
        });
        let free = |d: &Path| {
            let out = Command::new("df").arg("-k").arg(d).output().ok()?;
            Some(String::from_utf8(out.stdout).ok()?.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()? * 1024)
        };
        let never = AtomicBool::new(false);
        let need = GEMMA.size + GEMMA.text_size + SPARE;
        assert_eq!(install(&s, &dir, |_| Some(need - 1), &never, &|_, _| {}), Err(Failure::NoSpace(need)));
        assert!(asked.lock().unwrap().is_empty());
        let cancel = AtomicBool::new(false);
        let first = install(&s, &dir, free, &cancel, &|stage, n| if stage == Stage::Downloading && n > 500_000_000 { cancel.store(true, Ordering::Relaxed) });
        assert_eq!(first, Err(Failure::Cancelled));
        assert_eq!(install(&s, &dir, free, &never, &|_, _| {}), Err(Failure::Network));
        let done = install(&s, &dir, free, &never, &|_, _| {}).unwrap();
        let asked = asked.lock().unwrap().clone();
        println!("went on from {asked:?}");
        assert!(asked.len() == 3 && asked[0] == 0 && asked[1] > 500_000_000 && asked[2] > asked[1]);
        assert_eq!(files(&dir), [GEMMA.file]);
        assert_eq!(length(&done), GEMMA.text_size);
    }

    #[test]
    fn the_guard_passes_the_code_on_and_stops_the_program() {
        let run = |args: [&str; 2]| guarded(Path::new("/bin/sh")).args(args).stdout(Stdio::null()).spawn().unwrap();
        let mut c = run(["-c", "exit 7"]);
        // Not `wait`, which closes the pipe first.
        let code = loop {
            if let Some(s) = c.try_wait().unwrap() {
                break s.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(code, Some(7));
        let mut c = run(["-c", "exec sleep 30"]);
        std::thread::sleep(Duration::from_millis(200));
        assert!(c.try_wait().unwrap().is_none());
        let start = std::time::Instant::now();
        drop(c.stdin.take());
        c.wait().unwrap();
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
