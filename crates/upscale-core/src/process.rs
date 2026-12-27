//! Safe child-process execution with streaming output, progress polling and
//! cancellation support.
//!
//! On Windows every child is started with `CREATE_NO_WINDOW` so console
//! windows never flash. Reading stdout/stderr happens on dedicated threads to
//! avoid pipe deadlocks.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// `CREATE_NO_WINDOW` from the Win32 process creation flags.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Locks a mutex, recovering the inner value if a thread panicked while holding it.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn build_command(exe: &Path, args: &[String], cwd: Option<&Path>) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Holds the running child so another thread can terminate it for cancellation.
#[derive(Default)]
pub struct ProcessSlot {
    child: Mutex<Option<Child>>,
}

impl ProcessSlot {
    fn new(child: Child) -> Self {
        Self {
            child: Mutex::new(Some(child)),
        }
    }

    /// Kills the child process if it is still running. Errors are ignored.
    pub fn kill(&self) {
        let mut guard = lock(&self.child);
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
    }

    fn take(&self) -> Option<Child> {
        lock(&self.child).take()
    }
}

/// Shared cancellation state between a job and all child processes it spawned.
#[derive(Default)]
pub struct JobShared {
    cancelled: AtomicBool,
    slots: Mutex<Vec<Arc<ProcessSlot>>>,
}

impl JobShared {
    /// Creates a fresh, non-cancelled shared state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true after [`JobShared::cancel`] was called.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Marks the job cancelled and kills every registered child process.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.kill_all();
    }

    /// Kills every registered child process without marking the job cancelled.
    pub fn kill_all(&self) {
        let slots: Vec<Arc<ProcessSlot>> = lock(&self.slots).clone();
        for slot in slots {
            slot.kill();
        }
    }

    fn register(&self, slot: &Arc<ProcessSlot>) {
        lock(&self.slots).push(Arc::clone(slot));
    }
}

/// Result of a simple, fully buffered process run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SimpleResult {
    /// Exit code, or `-1` when spawning failed or the process was killed.
    pub code: i32,
    /// Captured stdout (lossy UTF-8).
    pub stdout: String,
    /// Captured stderr (lossy UTF-8).
    pub stderr: String,
}

/// Runs a process to completion with optional timeout, capturing all output.
///
/// Spawn failures are returned as `code = -1` with the error in `stderr` to
/// mirror the previous Electron helper contract.
pub fn run_simple(
    exe: &Path,
    args: &[String],
    cwd: Option<&Path>,
    timeout: Option<Duration>,
) -> SimpleResult {
    let mut cmd = build_command(exe, args, cwd);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            return SimpleResult {
                code: -1,
                stdout: String::new(),
                stderr: err.to_string(),
            }
        }
    };
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || read_all(stdout_pipe));
    let err_thread = std::thread::spawn(move || read_all(stderr_pipe));

    let started = Instant::now();
    let mut timed_out = false;
    let mut killed = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(-1),
            Ok(None) => {}
            Err(_) => break -1,
        }
        if let Some(limit) = timeout {
            if started.elapsed() >= limit && !timed_out {
                timed_out = true;
                let _ = child.kill();
                killed = true;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // A killed shell wrapper can leave grandchildren holding the pipes open.
    // Wait briefly for the readers to drain, then detach them instead of
    // hanging the caller forever.
    let grace = if killed {
        Duration::from_millis(250)
    } else {
        Duration::from_secs(2)
    };
    let deadline = Instant::now() + grace;
    let stdout = join_reader(out_thread, deadline);
    let stderr = join_reader(err_thread, deadline);
    SimpleResult {
        code,
        stdout,
        stderr,
    }
}

fn join_reader(handle: std::thread::JoinHandle<String>, deadline: Instant) -> String {
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            return String::new();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    handle.join().unwrap_or_default()
}

fn read_all(pipe: Option<impl Read>) -> String {
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Options for [`run_streaming`].
#[derive(Default)]
pub struct StreamOpts<'a> {
    /// Working directory of the child process.
    pub cwd: Option<&'a Path>,
    /// Extra environment variables set on the child process.
    pub env: Option<&'a [(String, String)]>,
    /// Receives decoded stdout chunks (lossy UTF-8). Called on a reader thread.
    pub on_stdout: Option<&'a mut (dyn FnMut(&str) + Send)>,
    /// Receives decoded stderr chunks (lossy UTF-8). Called on a reader thread.
    pub on_stderr: Option<&'a mut (dyn FnMut(&str) + Send)>,
    /// Interval in milliseconds for [`StreamOpts::on_tick`].
    pub tick_ms: Option<u64>,
    /// Called periodically on the waiting thread while the child runs.
    pub on_tick: Option<&'a mut dyn FnMut()>,
    /// Optional hard timeout after which the child is killed.
    pub timeout: Option<Duration>,
}

/// Result of a streaming process run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamResult {
    /// Exit code, or `-1` when spawning failed / the process was terminated.
    pub code: i32,
    /// Tail (last ~4000 characters) of stderr for diagnostics.
    pub stderr: String,
    /// Spawn error message when the executable could not be started.
    pub spawn_error: Option<String>,
}

const STDERR_TAIL_CHARS: usize = 4000;

fn push_tail(tail: &mut String, text: &str) {
    tail.push_str(text);
    let len = tail.len();
    if len > STDERR_TAIL_CHARS {
        let mut cut = len - STDERR_TAIL_CHARS;
        while cut < len && !tail.is_char_boundary(cut) {
            cut += 1;
        }
        tail.drain(..cut);
    }
}

/// Runs a process with streaming stdout/stderr callbacks until it exits.
///
/// The child is registered in `shared` so [`JobShared::cancel`] can kill it.
/// On spawn failure the function returns `code = -1` with `spawn_error` set.
pub fn run_streaming(
    exe: &Path,
    args: &[String],
    shared: &Arc<JobShared>,
    opts: StreamOpts<'_>,
) -> StreamResult {
    let StreamOpts {
        cwd,
        env,
        mut on_stdout,
        mut on_stderr,
        tick_ms,
        mut on_tick,
        timeout,
    } = opts;
    let mut cmd = build_command(exe, args, cwd);
    if let Some(pairs) = env {
        for (key, value) in pairs {
            cmd.env(key, value);
        }
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            let message = err.to_string();
            return StreamResult {
                code: -1,
                stderr: message.clone(),
                spawn_error: Some(message),
            };
        }
    };
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let slot = Arc::new(ProcessSlot::new(child));
    shared.register(&slot);
    let tail = Mutex::new(String::new());

    let exit_code = std::thread::scope(|scope| {
        if let Some(pipe) = stdout_pipe {
            scope.spawn(|| {
                pump(pipe, |text| {
                    if let Some(cb) = on_stdout.as_mut() {
                        cb(text);
                    }
                })
            });
        }
        if let Some(pipe) = stderr_pipe {
            let tail_ref = &tail;
            scope.spawn(|| {
                pump(pipe, |text| {
                    {
                        let mut guard = lock(tail_ref);
                        push_tail(&mut guard, text);
                    }
                    if let Some(cb) = on_stderr.as_mut() {
                        cb(text);
                    }
                })
            });
        }

        let started = Instant::now();
        let mut last_tick = Instant::now();
        let tick_every = tick_ms.map(Duration::from_millis);
        let mut exit_code = -1i32;
        loop {
            let status = {
                let mut guard = lock(&slot.child);
                match guard.as_mut() {
                    Some(child) => match child.try_wait() {
                        Ok(Some(status)) => Some(status.code().unwrap_or(-1)),
                        Ok(None) => None,
                        Err(_) => Some(-1),
                    },
                    None => Some(exit_code),
                }
            };
            if let Some(code) = status {
                exit_code = code;
                break;
            }
            if let Some(limit) = timeout {
                if started.elapsed() >= limit {
                    slot.kill();
                    exit_code = -1;
                    break;
                }
            }
            if let (Some(every), Some(cb)) = (tick_every, on_tick.as_mut()) {
                if last_tick.elapsed() >= every {
                    last_tick = Instant::now();
                    cb();
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        // Reap the child so readers observe EOF before the scope joins.
        if let Some(mut child) = slot.take() {
            let _ = child.wait();
        }
        exit_code
    });
    let _ = slot.take();
    let stderr = lock(&tail).clone();
    StreamResult {
        code: exit_code,
        stderr,
        spawn_error: None,
    }
}

fn pump(mut pipe: impl Read, mut on_chunk: impl FnMut(&str)) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.clear();
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf);
                on_chunk(&text);
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

/// Callback for piped child stdout chunks.
pub type OutputCallback = Box<dyn FnMut(&str) + Send>;

/// A child process with a writable `stdin` pipe and background stdout/stderr readers.
///
/// Used by pipelined AI mode to stream upscaled PNG frames directly into FFmpeg
/// as batches complete, keeping temp disk usage bounded to a single batch.
pub struct PipedChild {
    stdin: Option<ChildStdin>,
    slot: Arc<ProcessSlot>,
    tail: Arc<Mutex<String>>,
    out_thread: Option<std::thread::JoinHandle<()>>,
    err_thread: Option<std::thread::JoinHandle<()>>,
}

impl PipedChild {
    /// Spawns a child registered in `shared` with piped `stdin`, `stdout`, `stderr`.
    pub fn spawn(
        exe: &Path,
        args: &[String],
        cwd: Option<&Path>,
        shared: &Arc<JobShared>,
        on_stdout: Option<OutputCallback>,
    ) -> std::io::Result<Self> {
        let mut cmd = build_command(exe, args, cwd);
        cmd.stdin(Stdio::piped());
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take();
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let slot = Arc::new(ProcessSlot::new(child));
        shared.register(&slot);
        let tail = Arc::new(Mutex::new(String::new()));

        let out_thread = stdout_pipe.map(|pipe| {
            let mut cb = on_stdout;
            std::thread::spawn(move || {
                pump(pipe, |text| {
                    if let Some(f) = cb.as_mut() {
                        f(text);
                    }
                })
            })
        });
        let err_thread = stderr_pipe.map(|pipe| {
            let tail_ref = Arc::clone(&tail);
            std::thread::spawn(move || {
                pump(pipe, |text| {
                    let mut guard = lock(&tail_ref);
                    push_tail(&mut guard, text);
                })
            })
        });

        Ok(Self {
            stdin,
            slot,
            tail,
            out_thread,
            err_thread,
        })
    }

    /// Writes bytes to the child's `stdin` pipe.
    pub fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "stdin already closed",
            ));
        };
        stdin.write_all(bytes)
    }

    /// Closes `stdin`, waits for the child to exit, and returns its exit code + stderr tail.
    pub fn finish(mut self) -> StreamResult {
        // Closing stdin signals EOF to ffmpeg image2pipe.
        drop(self.stdin.take());
        let code = loop {
            let status = {
                let mut guard = lock(&self.slot.child);
                match guard.as_mut() {
                    Some(child) => match child.try_wait() {
                        Ok(Some(status)) => Some(status.code().unwrap_or(-1)),
                        Ok(None) => None,
                        Err(_) => Some(-1),
                    },
                    None => Some(-1),
                }
            };
            if let Some(c) = status {
                break c;
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        if let Some(mut child) = self.slot.take() {
            let _ = child.wait();
        }
        if let Some(h) = self.out_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.err_thread.take() {
            let _ = h.join();
        }
        let stderr = lock(&self.tail).clone();
        StreamResult {
            code,
            stderr,
            spawn_error: None,
        }
    }

    /// Aborts the child immediately (used on error/cancel).
    pub fn abort(mut self) {
        drop(self.stdin.take());
        self.slot.kill();
        if let Some(mut child) = self.slot.take() {
            let _ = child.wait();
        }
        if let Some(h) = self.out_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.err_thread.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_shared_cancel_sets_flag_and_kills_child() {
        let shared = Arc::new(JobShared::new());
        assert!(!shared.is_cancelled());
        let slot = Arc::new(ProcessSlot::default());
        shared.register(&slot);
        shared.cancel();
        assert!(shared.is_cancelled());
    }

    #[test]
    fn run_simple_captures_output_and_exit_code() {
        let exe = if cfg!(windows) { "cmd" } else { "sh" };
        let args: Vec<String> = if cfg!(windows) {
            vec!["/C".into(), "echo hi & echo err 1>&2 & exit 3".into()]
        } else {
            vec!["-c".into(), "echo hi; echo err >&2; exit 3".into()]
        };
        let res = run_simple(Path::new(exe), &args, None, Some(Duration::from_secs(10)));
        assert_eq!(res.code, 3);
        assert!(res.stdout.contains("hi"));
        assert!(res.stderr.contains("err"));
    }

    #[test]
    fn run_simple_reports_spawn_failure() {
        let res = run_simple(Path::new("/nonexistent/ups-tool"), &[], None, None);
        assert_eq!(res.code, -1);
        assert!(!res.stderr.is_empty());
    }

    #[test]
    fn run_simple_enforces_timeout() {
        let args: Vec<String> = if cfg!(windows) {
            vec!["/C".into(), "ping -n 5 127.0.0.1 >nul".into()]
        } else {
            vec!["-c".into(), "sleep 5".into()]
        };
        let exe = if cfg!(windows) { "cmd" } else { "sh" };
        let started = Instant::now();
        let res = run_simple(
            Path::new(exe),
            &args,
            None,
            Some(Duration::from_millis(150)),
        );
        assert_eq!(res.code, -1);
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
