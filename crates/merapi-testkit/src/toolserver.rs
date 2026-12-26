use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use crate::jdk::Jdk;

const SOURCE: &str = include_str!("../java/ToolServer.java");

pub struct ToolOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_u32(reader: &mut impl Read) -> std::io::Result<u32> {
    let mut bytes = [0u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn read_text(reader: &mut impl Read) -> std::io::Result<String> {
    let len = read_u32(reader)? as usize;
    let mut bytes = vec![0u8; len];
    reader.read_exact(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

impl Server {
    fn start(jdk: &Jdk, classes: &Path) -> std::io::Result<Server> {
        let mut child = Command::new(jdk.java())
            .arg("-XX:-UsePerfData")
            .arg("-Xshare:auto")
            .arg("-XX:TieredStopAtLevel=1")
            .arg("-cp")
            .arg(classes)
            .arg("ToolServer")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        Ok(Server {
            child,
            stdin,
            stdout,
        })
    }

    fn run(&mut self, tool: &str, args: &[String]) -> std::io::Result<ToolOutput> {
        if tool.contains('\n') || args.iter().any(|a| a.contains('\n')) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "tool server arguments cannot contain newlines",
            ));
        }
        let mut request = format!("{tool} {}\n", args.len());
        for arg in args {
            request.push_str(arg);
            request.push('\n');
        }
        self.stdin.write_all(request.as_bytes())?;
        self.stdin.flush()?;
        let code = read_u32(&mut self.stdout)? as i32;
        let stdout = read_text(&mut self.stdout)?;
        let stderr = read_text(&mut self.stdout)?;
        Ok(ToolOutput {
            code,
            stdout,
            stderr,
        })
    }
}

fn compiled(jdk: &Jdk) -> std::io::Result<PathBuf> {
    static DIRS: OnceLock<Mutex<HashMap<PathBuf, PathBuf>>> = OnceLock::new();
    let dirs = DIRS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut dirs = dirs.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = dirs.get(&jdk.home) {
        return Ok(dir.clone());
    }
    let dir = std::env::temp_dir().join(format!(
        "merapi-toolserver-{}-{}",
        std::process::id(),
        dirs.len()
    ));
    std::fs::create_dir_all(&dir)?;
    let source = dir.join("ToolServer.java");
    std::fs::write(&source, SOURCE)?;
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&dir)
        .arg(&source)
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other("cannot compile ToolServer"));
    }
    dirs.insert(jdk.home.clone(), dir.clone());
    Ok(dir)
}

thread_local! {
    static SERVERS: RefCell<HashMap<PathBuf, Server>> = RefCell::new(HashMap::new());
}

pub fn run(jdk: &Jdk, tool: &str, args: &[String]) -> std::io::Result<ToolOutput> {
    SERVERS.with(|servers| {
        let mut servers = servers.borrow_mut();
        if !servers.contains_key(&jdk.home) {
            let classes = compiled(jdk)?;
            servers.insert(jdk.home.clone(), Server::start(jdk, &classes)?);
        }
        let server = servers.get_mut(&jdk.home).expect("server started");
        match server.run(tool, args) {
            Ok(output) => Ok(output),
            Err(error) => {
                servers.remove(&jdk.home);
                Err(error)
            }
        }
    })
}
