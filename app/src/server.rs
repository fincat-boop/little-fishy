//! Runs the engine: llama.cpp's `llama-server`, a child process that listens on 127.0.0.1 only and answers
//! only to a key made for this run.
use panel_core::controller::{Job, Problem};
use panel_core::engine::{Engine, LlamaServer};
use panel_core::model::{guarded, GEMMA};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// An engine that keeps ending is not started again and again.
const STARTS: usize = 3;
const WITHIN: Duration = Duration::from_secs(300);
/// Loading takes a few seconds, more on the first run on a computer.
const PATIENCE: Duration = Duration::from_secs(90);

struct Running {
    child: Child,
    engine: Arc<LlamaServer>,
    since: Instant,
}

pub struct Server {
    binary: Option<PathBuf>,
    /// Folders that may hold a model.
    places: Vec<PathBuf>,
    running: Mutex<Option<Running>>,
    starts: Mutex<Vec<Instant>>,
    closed: AtomicBool,
}

impl Server {
    pub fn new(resources: Option<PathBuf>, places: Vec<PathBuf>) -> Server {
        let exe = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
        // Only the engine that came with the app: another version may behave differently.
        let binary = resources.map(|r| r.join("engine").join(exe)).filter(|p| p.is_file());
        Server { binary, places, running: Mutex::default(), starts: Mutex::default(), closed: AtomicBool::new(false) }
    }

    pub fn model(&self) -> Option<PathBuf> {
        self.places.iter().find_map(|d| a_model(d))
    }

    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts the engine if there is a model and nothing runs. Called every few seconds.
    pub fn keep(&self) {
        let mut slot = self.running();
        if self.closed.load(Ordering::Relaxed) || slot.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None))) {
            return;
        }
        *slot = None;
        let (Some(binary), Some(model)) = (&self.binary, self.model()) else { return };
        let mut starts = self.starts.lock().unwrap_or_else(|e| e.into_inner());
        starts.retain(|t| t.elapsed() < WITHIN);
        if starts.len() < STARTS {
            starts.push(Instant::now());
            // On Windows the graphics driver may be what ended it, so the next time without it.
            let graphics = !(cfg!(windows) && starts.len() > 1);
            *slot = start(binary, &model, graphics);
        }
    }

    /// The person asked for it, so earlier failures do not count.
    pub fn try_again(&self) {
        self.starts.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.keep();
    }

    /// The engine that answers now. Another program could take the port before the engine does. The engine
    /// then ends at once, and so nothing is sent before it has lived for a moment.
    fn engine(&self) -> Option<Arc<LlamaServer>> {
        let engine = {
            let mut slot = self.running();
            let r = slot.as_mut().filter(|r| r.since.elapsed() > Duration::from_secs(1))?;
            matches!(r.child.try_wait(), Ok(None)).then(|| r.engine.clone())?
        };
        engine.healthy().then_some(engine)
    }

    pub fn ready(&self) -> bool {
        self.engine().is_some()
    }

    pub fn stop(&self) {
        self.closed.store(true, Ordering::Relaxed);
        if let Some(mut r) = self.running().take() {
            // Closing the pipe is the signal to stop; see `guarded`.
            drop(r.child.stdin.take());
            if cfg!(windows) {
                let _ = r.child.kill();
            }
            // Quitting does not hang on it: the guard ends the engine also after the app is gone.
            for _ in 0..40 {
                if !matches!(r.child.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

impl Engine for Server {
    fn translate(&self, job: &Job, cancel: &AtomicBool, on_text: &mut dyn FnMut(&str)) -> Option<Result<String, Problem>> {
        let start = Instant::now();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(e) = self.engine() {
                return e.translate(job, cancel, on_text);
            }
            if self.running().is_none() || start.elapsed() > PATIENCE {
                return Some(Err(Problem::EngineMissing));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn start(binary: &Path, model: &Path, graphics: bool) -> Option<Running> {
    let key = random_key()?;
    let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).ok()?.port();
    let mut command = guarded(binary);
    // Settings for llama.cpp in the person's environment must not open anything up.
    for (name, _) in std::env::vars_os().filter(|(n, _)| ["LLAMA_", "GGML_", "HF_"].iter().any(|p| n.to_string_lossy().starts_with(p))) {
        command.env_remove(name);
    }
    let child = command
        .arg("--model")
        .arg(model)
        .args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .args(if graphics { &["--n-gpu-layers", "99"][..] } else { &["--device", "none"] })
        .args(["--ctx-size", "4096", "--parallel", "1", "--offline", "--no-webui", "--log-disable"])
        // No endpoint that shows prompts, and no store of old ones in memory.
        .args(["--no-slots", "--cache-ram", "0"])
        // Keeps the instructions between texts, or the whole of them is read again each time: without a graphics card that is half
        // of the wait. Takes some 400 MB more.
        .args(if cfg!(windows) { &["--swa-full"][..] } else { &[] })
        // Through the environment, because other users can see command lines.
        .env("LLAMA_API_KEY", &key)
        // Its log can contain prompts, so it goes nowhere.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    panel_core::model::tie(&child);
    Some(Running { child, engine: Arc::new(LlamaServer::new(port, key)), since: Instant::now() })
}

/// The one that fishy downloads, or else any other that was put there.
fn a_model(dir: &Path) -> Option<PathBuf> {
    let ours = dir.join(GEMMA.file);
    if ours.is_file() {
        return Some(ours);
    }
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "gguf"))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Without a source of randomness there is no key, and no engine.
fn random_key() -> Option<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).ok()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn setup(name: &str, script: &str) -> (Server, PathBuf) {
        let d = std::env::temp_dir().join(format!("fishy-server-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("engine")).unwrap();
        let exe = d.join("engine/llama-server");
        std::fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        (Server::new(Some(d.clone()), vec![d.join("models")]), d)
    }

    #[test]
    fn starts_once_there_is_a_model_and_gives_up_on_one_that_fails() {
        let (s, d) = setup("fails", "echo x >> \"$(dirname \"$0\")/../runs\"; exit 1");
        s.keep();
        assert!(s.model().is_none() && s.running().is_none());
        std::fs::create_dir_all(d.join("models")).unwrap();
        std::fs::write(d.join("models/other.gguf"), "").unwrap();
        std::fs::write(d.join("models/zz.gguf.download"), "").unwrap();
        assert!(s.model().unwrap().ends_with("other.gguf"));
        for _ in 0..6 {
            s.keep();
            std::thread::sleep(Duration::from_millis(400));
        }
        assert_eq!(std::fs::read_to_string(d.join("runs")).unwrap().lines().count(), STARTS);
    }

    #[test]
    fn stops_the_engine_and_never_starts_it_again() {
        let (s, d) = setup("stops", "exec sleep 30");
        std::fs::create_dir_all(d.join("models")).unwrap();
        std::fs::write(d.join("models").join(GEMMA.file), "").unwrap();
        s.keep();
        assert!(s.running().is_some() && !s.ready());
        let start = Instant::now();
        s.stop();
        assert!(start.elapsed() < Duration::from_secs(2));
        s.keep();
        assert!(s.running().is_none());
    }

    /// PANEL_ENGINE is a folder with `engine/`, PANEL_MODELS one with a model.
    #[test]
    #[ignore]
    fn the_real_engine() {
        let var = |n: &str| PathBuf::from(std::env::var(n).unwrap());
        let s = Server::new(Some(var("PANEL_ENGINE")), vec![var("PANEL_MODELS")]);
        s.keep();
        use panel_core::lang::Lang;
        for (from, to, text) in [(Lang::He, Lang::En, "נפגש ביום שלישי בשמונה?"), (Lang::En, Lang::He, "Sounds good, see you there")] {
            let job = Job { ticket: 1, text: text.into(), from, to, tone: Default::default(), plain: false };
            let start = Instant::now();
            let out = panel_core::help::translate(&s, &Default::default(), &job, &AtomicBool::new(false), &mut |_| {});
            println!("{:?} {text} -> {out:?}", start.elapsed());
            assert!(matches!(out, Some(Ok(_))));
        }
        let port = s.running().as_ref().map(|r| r.child.id());
        println!("guard {port:?}");
        if let Ok(n) = std::env::var("PANEL_WAIT") {
            std::thread::sleep(Duration::from_secs(n.parse().unwrap()));
        }
        s.stop();
    }
}
