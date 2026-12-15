use rustc_hash::FxHashMap;
use std::ffi::OsString;
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{BufWriter, IsTerminal, LineWriter, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use merapi_diag::Mode;

use crate::options::{Action, Options, SearchPathKind};
use crate::{Output, argfile, options};

pub const SERVE: &str = "MERAPI_DAEMON_SERVE";
const MAGIC: &[u8; 8] = b"MERAPI\x00\x01";
const STDOUT: u8 = 1;
const STDERR: u8 = 2;
const EXIT: u8 = 3;
const REFUSE: u8 = 4;
const ACK: u8 = 5;
const SPAWN_TIMEOUT: Duration = Duration::from_secs(10);
const ACK_TIMEOUT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_SOCKET_PATH: usize = 100;

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn enabled() -> bool {
    setting("MERAPI_DAEMON").is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes" | "on"))
}

fn number(name: &str, default: u64) -> u64 {
    setting(name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn instances() -> u64 {
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    number("MERAPI_DAEMON_MAX", cpus.min(4)).max(1)
}

const PATH_FLAGS: &[&str] = &[
    "-h",
    "-Xstdout",
    "-bootclasspath",
    "--boot-class-path",
    "-extdirs",
    "--extension-directories",
    "-endorseddirs",
    "--endorsed-dirs",
];

const KEY_VARIABLES: &[&str] = &[
    "CLASSPATH",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LC_MESSAGES",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
];

const PER_PROCESS_VM_OPTIONS: &[&str] = &[
    "-Xlog",
    "-verbose",
    "-Xcheck",
    "-Xdebug",
    "-Xrunjdwp",
    "-Xshare:dump",
    "-javaagent",
    "-agentlib",
    "-agentpath",
    "-XX:+Print",
    "-XX:+Trace",
    "-XX:+Log",
    "-XX:+Verbose",
    "-XX:+HeapDump",
    "-XX:HeapDump",
    "-XX:NativeMemoryTracking",
    "-XX:OnError",
    "-XX:OnOutOfMemoryError",
    "-XX:+CrashOnOutOfMemoryError",
    "-XX:+ExitOnOutOfMemoryError",
    "-XX:ErrorFile",
    "-XX:StartFlightRecording",
    "-XX:FlightRecorderOptions",
    "-XX:ArchiveClassesAtExit",
    "-XX:+AutoCreateSharedArchive",
];

fn per_process(option: &str) -> bool {
    PER_PROCESS_VM_OPTIONS.iter().any(|p| option.starts_with(p))
}

fn relative_list(value: &str) -> bool {
    let value = value.split_once('=').map_or(value, |(_, rest)| rest);
    std::env::split_paths(value).any(|p| !p.as_os_str().is_empty() && p.is_relative())
}

fn cwd_dependent(options: &Options) -> bool {
    if options.sources.iter().any(|s| s.is_relative()) {
        return true;
    }
    let dirs = [&options.output_dir, &options.source_output];
    if dirs
        .iter()
        .any(|d| d.as_ref().is_some_and(|d| d.is_relative()))
    {
        return true;
    }
    if options
        .search_paths
        .iter()
        .any(|(_, value)| relative_list(value))
    {
        return true;
    }
    let modules = &options.modules;
    if modules
        .system
        .as_deref()
        .is_some_and(|s| s != "none" && Path::new(s).is_relative())
        || modules.module_source_path.iter().any(|v| relative_list(v))
        || modules.patch_module.iter().any(|v| relative_list(v))
    {
        return true;
    }
    for pair in options.args.windows(2) {
        let flag = pair[0].as_str();
        let joined = flag.split_once('=').map(|(name, _)| name);
        if PATH_FLAGS.contains(&flag) && relative_list(&pair[1]) {
            return true;
        }
        if joined.is_some_and(|name| PATH_FLAGS.contains(&name)) && relative_list(flag) {
            return true;
        }
    }
    if options.args.iter().any(|a| {
        a.strip_prefix("-Xbootclasspath")
            .and_then(|rest| rest.split_once(':'))
            .is_some_and(|(_, value)| relative_list(value))
    }) {
        return true;
    }
    let class_path = options
        .search_paths
        .iter()
        .any(|(kind, _)| *kind == SearchPathKind::Class);
    !class_path && crate::env::var_os("CLASSPATH").is_none()
}

fn parse(program: &str, args: &[String]) -> Option<Options> {
    let program_mode = crate::mode_from_program(program);
    let expanded = argfile::expand(args.to_vec()).ok()?;
    let mode = crate::last_mode(&expanded).unwrap_or(program_mode);
    let mut all = Vec::new();
    let mut mode_now = mode;
    if mode != Mode::Ecj
        && let Some(value) = crate::env::var_os("JDK_JAVAC_OPTIONS")
    {
        let tokens = argfile::tokenize_env(&value.to_string_lossy()).ok()?;
        all = argfile::expand(tokens).ok()?;
        mode_now = crate::last_mode(&expanded)
            .or_else(|| crate::last_mode(&all))
            .unwrap_or(program_mode);
    }
    all.extend(expanded);
    options::parse(mode_now, all).ok()
}

fn key(program: &str, args: &[String]) -> Option<String> {
    let options = parse(program, args)?;
    if options.action != Action::Compile {
        return None;
    }
    let mut hasher = std::hash::DefaultHasher::new();
    crate::VERSION.hash(&mut hasher);
    crate::COMMIT.hash(&mut hasher);
    let exe = std::env::current_exe().ok()?;
    let meta = std::fs::metadata(&exe).ok()?;
    exe.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    meta.modified().ok().hash(&mut hasher);
    crate::pipeline::find_java_home().hash(&mut hasher);
    let vm = options.vm_options();
    let tool_options = ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS"]
        .iter()
        .filter_map(crate::env::var_os)
        .map(|value| value.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let tokens = tool_options.iter().flat_map(|v| v.split_whitespace());
    if vm.iter().map(String::as_str).chain(tokens).any(per_process) {
        return None;
    }
    vm.hash(&mut hasher);
    for name in KEY_VARIABLES {
        (name, crate::env::var_os(name)).hash(&mut hasher);
    }
    if cwd_dependent(&options) {
        std::env::current_dir().ok()?.hash(&mut hasher);
    }
    Some(format!("{:016x}", hasher.finish()))
}

fn uid() -> u32 {
    unsafe { libc::geteuid() }
}

fn directory() -> Option<PathBuf> {
    let dir = match setting("MERAPI_DAEMON_DIR") {
        Some(dir) => std::path::absolute(dir).ok()?,
        None => match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
            Some(runtime) => PathBuf::from(runtime).join("merapi"),
            None => std::env::temp_dir().join(format!("merapi-{}", uid())),
        },
    };
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .ok()?;
    let meta = std::fs::symlink_metadata(&dir).ok()?;
    (meta.is_dir() && meta.uid() == uid() && meta.mode() & 0o077 == 0).then_some(dir)
}

fn with_suffix(stem: &Path, suffix: &str) -> PathBuf {
    let mut name = stem.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn try_lock(stem: &Path) -> Option<File> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(with_suffix(stem, ".lock"))
        .ok()?;
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    (locked == 0).then_some(file)
}

fn put(out: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)
}

fn take(input: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    let mut bytes = vec![0; u32::from_le_bytes(len) as usize];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn take_string(input: &mut impl Read) -> std::io::Result<String> {
    String::from_utf8(take(input)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

fn take_count(input: &mut impl Read) -> std::io::Result<usize> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    Ok(u32::from_le_bytes(len) as usize)
}

struct Request {
    key: String,
    program: String,
    cwd: PathBuf,
    args: Vec<String>,
    env: FxHashMap<OsString, OsString>,
    terminal: bool,
}

fn send_request(out: &mut impl Write, request: &Request) -> std::io::Result<()> {
    out.write_all(MAGIC)?;
    put(out, request.key.as_bytes())?;
    put(out, request.program.as_bytes())?;
    put(out, request.cwd.as_os_str().as_bytes())?;
    out.write_all(&(request.args.len() as u32).to_le_bytes())?;
    for arg in &request.args {
        put(out, arg.as_bytes())?;
    }
    out.write_all(&(request.env.len() as u32).to_le_bytes())?;
    for (name, value) in &request.env {
        put(out, name.as_bytes())?;
        put(out, value.as_bytes())?;
    }
    out.write_all(&[u8::from(request.terminal)])?;
    out.flush()
}

fn read_request(input: &mut impl Read) -> std::io::Result<Request> {
    let mut magic = [0; 8];
    input.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "protocol",
        ));
    }
    let key = take_string(input)?;
    let program = take_string(input)?;
    let cwd = PathBuf::from(OsString::from_vec(take(input)?));
    let mut args = Vec::new();
    for _ in 0..take_count(input)? {
        args.push(take_string(input)?);
    }
    let mut env = FxHashMap::default();
    for _ in 0..take_count(input)? {
        let name = OsString::from_vec(take(input)?);
        let value = OsString::from_vec(take(input)?);
        env.insert(name, value);
    }
    let mut terminal = [0];
    input.read_exact(&mut terminal)?;
    Ok(Request {
        key,
        program,
        cwd,
        args,
        env,
        terminal: terminal[0] != 0,
    })
}

enum Reply {
    Done(Vec<(u8, Vec<u8>)>, i32),
    Refused,
}

fn read_reply(input: &mut impl Read) -> std::io::Result<Reply> {
    let mut chunks = Vec::new();
    loop {
        let mut tag = [0];
        input.read_exact(&mut tag)?;
        match tag[0] {
            STDOUT | STDERR => chunks.push((tag[0], take(input)?)),
            EXIT => {
                let mut code = [0; 4];
                input.read_exact(&mut code)?;
                return Ok(Reply::Done(chunks, i32::from_le_bytes(code)));
            }
            _ => return Ok(Reply::Refused),
        }
    }
}

fn open_files_limit() -> libc::c_int {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    let known = unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } == 0;
    let cur = if known { limit.rlim_cur } else { 1024 };
    libc::c_int::try_from(cur.min(65536)).unwrap_or(65536)
}

fn spawn(stem: &Path, socket: &Path) -> Option<UnixStream> {
    let _ = std::fs::remove_file(socket);
    let exe = std::env::current_exe().ok()?;
    let log = File::create(with_suffix(stem, ".log")).ok();
    let mut command = std::process::Command::new(exe);
    command
        .env(SERVE, stem)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log.map_or_else(std::process::Stdio::null, std::process::Stdio::from));
    let limit = open_files_limit();
    unsafe {
        command.pre_exec(move || {
            libc::setsid();
            libc::chdir(c"/".as_ptr());
            for fd in 3..limit {
                libc::close(fd);
            }
            Ok(())
        });
    }
    let mut child = command.spawn().ok()?;
    let started = Instant::now();
    loop {
        if let Ok(stream) = UnixStream::connect(socket) {
            return Some(stream);
        }
        if started.elapsed() > SPAWN_TIMEOUT || !matches!(child.try_wait(), Ok(None)) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn exchange(mut stream: UnixStream, request: &Request) -> std::io::Result<Reply> {
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    send_request(&mut stream, request)?;
    stream.set_read_timeout(Some(ACK_TIMEOUT))?;
    let mut input = std::io::BufReader::new(stream);
    let mut tag = [0];
    input.read_exact(&mut tag)?;
    if tag[0] != ACK {
        return Ok(Reply::Refused);
    }
    input.get_ref().set_read_timeout(None)?;
    read_reply(&mut input)
}

pub fn client(program: &str, args: &[String]) -> Option<i32> {
    if !enabled() {
        return None;
    }
    let key = key(program, args)?;
    let dir = directory()?;
    let longest = dir.join(format!("{key}-{}.sock", instances()));
    if longest.as_os_str().len() > MAX_SOCKET_PATH {
        return None;
    }
    let request = Request {
        key: key.clone(),
        program: program.to_string(),
        cwd: std::env::current_dir().ok()?,
        args: args.to_vec(),
        env: std::env::vars_os().collect(),
        terminal: std::io::stderr().is_terminal(),
    };
    for slot in 0..instances() {
        let stem = dir.join(format!("{key}-{slot}"));
        let Some(lock) = try_lock(&stem) else {
            continue;
        };
        let socket = with_suffix(&stem, ".sock");
        let stream = match UnixStream::connect(&socket) {
            Ok(stream) => stream,
            Err(_) => spawn(&stem, &socket)?,
        };
        let reply = exchange(stream, &request);
        let (chunks, code) = match reply {
            Ok(Reply::Done(chunks, code)) => (chunks, code),
            Ok(Reply::Refused) => return None,
            Err(_) => {
                let _ = std::fs::remove_file(&socket);
                return None;
            }
        };
        drop(lock);
        let stdout = std::io::stdout();
        let stderr = std::io::stderr();
        for (tag, bytes) in chunks {
            if tag == STDOUT {
                let mut out = stdout.lock();
                let _ = out.write_all(&bytes);
                let _ = out.flush();
            } else {
                let _ = stderr.lock().write_all(&bytes);
            }
        }
        return Some(code);
    }
    None
}

type Frames = Arc<Mutex<BufWriter<UnixStream>>>;

struct FrameWriter {
    tag: u8,
    frames: Frames,
}

fn frame(frames: &Frames, tag: u8, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    if let Ok(mut out) = frames.lock() {
        let _ = out.write_all(&[tag]);
        let _ = put(&mut *out, bytes);
    }
}

impl Write for FrameWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        frame(&self.frames, self.tag, buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn resident_bytes() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    Some(pages * u64::try_from(page).ok()?)
}

enum Served {
    Ok,
    Panicked,
}

struct Daemon {
    key: String,
    stem: PathBuf,
    inode: Option<u64>,
    disabled: AtomicBool,
}

fn signal(frames: &Frames, tag: u8) {
    if let Ok(mut out) = frames.lock() {
        let _ = out.write_all(&[tag]);
        let _ = out.flush();
    }
}

fn watch_hangup(stream: UnixStream, done: Arc<AtomicBool>, daemon: &Daemon) {
    let (stem, inode) = (daemon.stem.clone(), daemon.inode);
    let _ = std::thread::Builder::new()
        .name("merapi-daemon-hangup".into())
        .spawn(move || {
            let fd = stream.as_raw_fd();
            while !done.load(Ordering::Acquire) {
                let mut poll = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                if unsafe { libc::poll(&mut poll, 1, 100) } <= 0 {
                    continue;
                }
                let mut byte = [0u8; 1];
                let peeked = unsafe {
                    libc::recv(
                        fd,
                        byte.as_mut_ptr().cast(),
                        1,
                        libc::MSG_PEEK | libc::MSG_DONTWAIT,
                    )
                };
                let closed = peeked == 0
                    || (peeked < 0
                        && std::io::Error::last_os_error().kind()
                            != std::io::ErrorKind::WouldBlock);
                if closed && !done.load(Ordering::Acquire) {
                    abort(&stem, inode);
                }
                if peeked > 0 {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
}

fn handle(stream: UnixStream, daemon: &Daemon) -> Served {
    let Ok(reader) = stream.try_clone() else {
        return Served::Ok;
    };
    let Ok(request) = read_request(&mut std::io::BufReader::new(reader)) else {
        return Served::Ok;
    };
    let watched = stream.try_clone();
    let frames: Frames = Arc::new(Mutex::new(BufWriter::with_capacity(64 * 1024, stream)));
    if request.key != daemon.key
        || daemon.disabled.load(Ordering::Relaxed)
        || std::env::set_current_dir(&request.cwd).is_err()
    {
        signal(&frames, REFUSE);
        return Served::Ok;
    }
    signal(&frames, ACK);
    let done = Arc::new(AtomicBool::new(false));
    if let Ok(watched) = watched {
        watch_hangup(watched, done.clone(), daemon);
    }
    crate::env::set_override(Some(request.env));
    merapi_jvm::set_working_dir(Some(request.cwd.clone()));
    let sink = frames.clone();
    merapi_jvm::set_err_sink(Some(Box::new(move |bytes: &[u8]| {
        frame(&sink, STDERR, bytes)
    })));
    let worker = frames.clone();
    let Request {
        program,
        args,
        terminal,
        ..
    } = request;
    let result = std::thread::Builder::new()
        .name("merapi".to_string())
        .stack_size(crate::MAIN_STACK_SIZE)
        .spawn(move || {
            let mut stdout = LineWriter::new(FrameWriter {
                tag: STDOUT,
                frames: worker.clone(),
            });
            let mut stderr = FrameWriter {
                tag: STDERR,
                frames: worker,
            };
            let mut output = Output {
                stdout: &mut stdout,
                stderr: &mut stderr,
                stderr_is_terminal: terminal,
            };
            let (code, mode) = crate::run(&program, args, &mut output);
            let _ = stdout.flush();
            code.code(mode)
        })
        .ok()
        .map(|handle| handle.join());
    done.store(true, Ordering::Release);
    merapi_jvm::set_err_sink(None);
    crate::env::set_override(None);
    let rehome_failed = merapi_jvm::rehome_failed();
    merapi_jvm::set_working_dir(None);
    if rehome_failed {
        daemon.disabled.store(true, Ordering::Relaxed);
        signal(&frames, REFUSE);
        return Served::Ok;
    }
    match result {
        Some(Ok(code)) => {
            if let Ok(mut out) = frames.lock() {
                let _ = out.write_all(&[EXIT]);
                let _ = out.write_all(&code.to_le_bytes());
                let _ = out.flush();
            }
            Served::Ok
        }
        _ => {
            signal(&frames, REFUSE);
            Served::Panicked
        }
    }
}

fn remove_files(stem: &Path, socket_inode: Option<u64>) {
    let socket = with_suffix(stem, ".sock");
    if socket_inode.is_some()
        && std::fs::symlink_metadata(&socket).map(|m| m.ino()).ok() == socket_inode
    {
        let _ = std::fs::remove_file(&socket);
    }
    let _ = std::fs::remove_file(with_suffix(stem, ".pid"));
}

fn shutdown(stem: &Path, socket_inode: Option<u64>) -> ! {
    remove_files(stem, socket_inode);
    merapi_jvm::exit_process(0);
    std::process::exit(0)
}

fn abort(stem: &Path, socket_inode: Option<u64>) -> ! {
    remove_files(stem, socket_inode);
    unsafe { libc::_exit(1) }
}

pub fn serve(stem: PathBuf) -> i32 {
    unsafe { std::env::remove_var(SERVE) };
    let Some(key) = stem
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.rsplit_once('-'))
        .map(|(key, _)| key.to_string())
    else {
        return 2;
    };
    let socket = with_suffix(&stem, ".sock");
    let Ok(listener) = UnixListener::bind(&socket) else {
        return 1;
    };
    let inode = std::fs::symlink_metadata(&socket).map(|m| m.ino()).ok();
    let _ = std::fs::write(
        with_suffix(&stem, ".pid"),
        format!("{}\n", std::process::id()),
    );
    crate::SERVING.store(true, Ordering::Relaxed);
    merapi_jvm::set_err_sink(None);
    let idle = Duration::from_secs(number("MERAPI_DAEMON_IDLE", 600));
    let max_rss = number("MERAPI_DAEMON_MAX_RSS", 4096).saturating_mul(1024 * 1024);
    let origin = Instant::now();
    let last = Arc::new(AtomicU64::new(0));
    let busy = Arc::new(AtomicBool::new(false));
    {
        let (stem, last, busy) = (stem.clone(), last.clone(), busy.clone());
        let tick = (idle / 4).clamp(Duration::from_millis(100), Duration::from_secs(5));
        let idle_now = move || {
            !busy.load(Ordering::Acquire)
                && origin
                    .elapsed()
                    .saturating_sub(Duration::from_millis(last.load(Ordering::Acquire)))
                    > idle
        };
        let _ = std::thread::Builder::new()
            .name("merapi-daemon-watchdog".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(tick);
                    let gone = std::fs::symlink_metadata(with_suffix(&stem, ".sock"))
                        .map(|m| m.ino())
                        .ok()
                        != inode;
                    if (gone || idle_now())
                        && let Some(_lock) = try_lock(&stem)
                        && (gone || idle_now())
                    {
                        shutdown(&stem, inode);
                    }
                }
            });
    }
    let daemon = Daemon {
        key,
        stem: stem.clone(),
        inode,
        disabled: AtomicBool::new(false),
    };
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        busy.store(true, Ordering::Release);
        let served = handle(stream, &daemon);
        last.store(origin.elapsed().as_millis() as u64, Ordering::Release);
        busy.store(false, Ordering::Release);
        let heavy = resident_bytes().is_some_and(|rss| rss > max_rss);
        if matches!(served, Served::Panicked) || heavy {
            shutdown(&stem, inode);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip() {
        let request = Request {
            key: "k".into(),
            program: "javac".into(),
            cwd: PathBuf::from("/w"),
            args: vec!["-d".into(), "out".into()],
            env: [(OsString::from("A"), OsString::from("b"))]
                .into_iter()
                .collect(),
            terminal: true,
        };
        let mut bytes = Vec::new();
        send_request(&mut bytes, &request).unwrap();
        let back = read_request(&mut bytes.as_slice()).unwrap();
        assert_eq!(back.key, "k");
        assert_eq!(back.program, "javac");
        assert_eq!(back.cwd, PathBuf::from("/w"));
        assert_eq!(back.args, request.args);
        assert_eq!(back.env, request.env);
        assert!(back.terminal);
    }

    #[test]
    fn relative_paths_tie_the_daemon_to_the_directory() {
        let parsed = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            parse("javac", &args).unwrap()
        };
        assert!(!cwd_dependent(&parsed(&[
            "-cp",
            "/a:/b",
            "-d",
            "/out",
            "/src/A.java"
        ])));
        assert!(cwd_dependent(&parsed(&[
            "-cp", "/a", "-d", "/out", "A.java"
        ])));
        assert!(cwd_dependent(&parsed(&[
            "-cp",
            "/a:lib",
            "-d",
            "/out",
            "/src/A.java"
        ])));
        assert!(cwd_dependent(&parsed(&[
            "-cp", "/a", "-d", "out", "/A.java"
        ])));
        assert!(cwd_dependent(&parsed(&[
            "-cp",
            "/a",
            "-processorpath",
            "p.jar",
            "/A.java"
        ])));
        assert!(cwd_dependent(&parsed(&["-cp", "/a", "-h", "h", "/A.java"])));
        if std::env::var_os("CLASSPATH").is_none() {
            assert!(cwd_dependent(&parsed(&["-d", "/out", "/A.java"])));
        }
    }
}
