use std::ffi::{CString, c_void};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

use jni::objects::{
    GlobalRef, JByteArray, JClass, JIntArray, JObject, JObjectArray, JString, JValue,
};
use jni::{JNIEnv, JavaVM, sys};

mod backup;

pub use backup::Backup;

mod bridge {
    include!(concat!(env!("OUT_DIR"), "/bridge_classes.rs"));
}

const VM_OPTIONS: &[&str] = &[
    "--add-opens=jdk.compiler/com.sun.tools.javac.api=ALL-UNNAMED",
    "--add-exports=jdk.compiler/com.sun.tools.javac.file=ALL-UNNAMED",
    "--add-opens=jdk.compiler/com.sun.tools.javac.main=ALL-UNNAMED",
    "--add-exports=jdk.compiler/com.sun.tools.javac.model=ALL-UNNAMED",
    "--add-exports=jdk.compiler/com.sun.tools.javac.parser=ALL-UNNAMED",
    "--add-opens=jdk.compiler/com.sun.tools.javac.processing=ALL-UNNAMED",
    "--add-exports=jdk.compiler/com.sun.tools.javac.resources=ALL-UNNAMED",
    "--add-exports=jdk.compiler/com.sun.tools.javac.util=ALL-UNNAMED",
    "--add-exports=jdk.compiler/com.sun.tools.javac.jvm=ALL-UNNAMED",
    "--add-opens=jdk.compiler/com.sun.tools.javac.code=ALL-UNNAMED",
    "--add-opens=jdk.compiler/com.sun.tools.javac.comp=ALL-UNNAMED",
    "--add-opens=jdk.compiler/com.sun.tools.javac.tree=ALL-UNNAMED",
];

const LOADER: &str = "org.merapi.bridge.BridgeLoader";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JvmError {
    NoLibjvm(PathBuf),
    Load(String),
    Create(i32),
    NoBridge,
    Java(String),
    Reconfigured,
    Embedded,
    Attach(String),
}

impl std::fmt::Display for JvmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JvmError::NoLibjvm(home) => write!(f, "no JVM library found in {}", home.display()),
            JvmError::Load(message) => write!(f, "cannot load the JVM: {message}"),
            JvmError::Create(code) => write!(f, "cannot create the JVM (JNI error {code})"),
            JvmError::NoBridge => write!(f, "this Merapi binary was built without its Java bridge"),
            JvmError::Java(message) => write!(f, "{message}"),
            JvmError::Reconfigured => write!(f, "the JVM is already running with other options"),
            JvmError::Attach(message) => {
                write!(f, "cannot run the processor host in this JVM: {message}")
            }
            JvmError::Embedded => write!(
                f,
                "Merapi runs inside a JVM: processors and plug-ins are run by javac there"
            ),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VmConfig {
    pub java_home: PathBuf,
    pub options: Vec<String>,
    pub dump_archive: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct HostRequest {
    pub options: Vec<String>,
    pub files: Vec<String>,
    pub class_names: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostStatus {
    Ok,
    Error,
    Usage,
    SysErr,
    Uncaught,
    Abnormal,
    Unavailable,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    Error,
    Warning,
    MandatoryWarning,
    Note,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostDiagnostic {
    pub kind: DiagnosticKind,
    pub code: String,
    pub path: Option<PathBuf>,
    pub position: Option<u64>,
    pub line: Option<u64>,
    pub column: Option<u64>,
    pub message: String,
    pub analysis: bool,
    pub options_phase: bool,
    pub javac_key: bool,
    pub output_mark: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Rewritten {
    pub path: PathBuf,
    pub text: String,
    pub origins: Vec<[i32; 3]>,
}

#[derive(Clone)]
pub struct Outputs {
    outputs: GlobalRef,
    filter: String,
    attach: Option<Attach>,
}

impl std::fmt::Debug for Outputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outputs")
            .field("filter", &self.filter)
            .finish_non_exhaustive()
    }
}

impl Outputs {
    pub fn intercepts(&self, bytes: &[u8]) -> bool {
        let filter = self.filter.as_bytes();
        filter.is_empty() || bytes.windows(filter.len()).any(|w| w == filter)
    }

    pub fn intercept(&self, classes: Vec<(String, Vec<u8>)>) -> Result<Vec<Intercepted>, JvmError> {
        let (reply, receiver) = channel();
        let outputs = self.outputs.clone();
        let job: Job = Box::new(move |state| {
            let result = state.and_then(|(env, loader)| {
                env.with_local_frame(16, |env| {
                    Ok::<_, jni::errors::Error>(
                        intercept(env, loader, &outputs, classes).map_err(|e| java_error(env, e)),
                    )
                })
                .map_err(|e| JvmError::Java(e.to_string()))
                .flatten()
            });
            drop(outputs);
            let _ = reply.send(result);
        });
        match (&self.attach, HOST.get()) {
            (Some(attach), _) => spawn_attached(attach.clone(), job),
            (None, Some(host)) => {
                let _ = host.jobs.lock().unwrap().send(job);
            }
            (None, None) => return Err(stopped()),
        }
        receiver.recv().unwrap_or_else(|_| Err(stopped()))
    }
}

#[derive(Clone, Debug)]
pub struct Intercepted {
    pub written: Result<Vec<u8>, String>,
    pub diagnostics: Vec<HostDiagnostic>,
}

fn intercept(
    env: &mut JNIEnv,
    loader: &GlobalRef,
    outputs: &GlobalRef,
    classes: Vec<(String, Vec<u8>)>,
) -> jni::errors::Result<Vec<Intercepted>> {
    let host = load_class(env, loader, "org.merapi.bridge.Host")?;
    let names: Vec<String> = classes.iter().map(|(n, _)| n.replace('/', ".")).collect();
    let names = string_array(env, &names)?;
    let array = env.new_object_array(classes.len() as i32, "[B", JObject::null())?;
    for (i, (_, bytes)) in classes.into_iter().enumerate() {
        let bytes = env.byte_array_from_slice(&bytes)?;
        env.set_object_array_element(&array, i as i32, &bytes)?;
        env.delete_local_ref(bytes)?;
    }
    let answers = env
        .call_static_method(
            host,
            "intercept",
            "([Ljava/lang/Object;[Ljava/lang/String;[[B)[Ljava/lang/Object;",
            &[
                JValue::Object(outputs.as_obj()),
                JValue::Object(&names),
                JValue::Object(&array),
            ],
        )?
        .l()?;
    let answers = JObjectArray::from(answers);
    let mut out = Vec::new();
    for i in 0..env.get_array_length(&answers)? {
        let answer = JObjectArray::from(env.get_object_array_element(&answers, i)?);
        let bytes = env.get_object_array_element(&answer, 0)?;
        let written = if bytes.is_null() {
            let error = env.get_object_array_element(&answer, 1)?;
            Err(read_string(env, error)?)
        } else {
            let bytes = JByteArray::from(bytes);
            let written = env.convert_byte_array(&bytes)?;
            env.delete_local_ref(bytes)?;
            Ok(written)
        };
        let fields = env.get_object_array_element(&answer, 2)?;
        let diagnostics = diagnostics(read_strings(env, fields)?);
        env.delete_local_ref(answer)?;
        out.push(Intercepted {
            written,
            diagnostics,
        });
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct HostResult {
    pub status: HostStatus,
    pub diagnostics: Vec<HostDiagnostic>,
    pub sources: Vec<PathBuf>,
    pub classes: Vec<PathBuf>,
    pub resources: Vec<PathBuf>,
    pub output: String,
    pub stdout: String,
    pub rewritten: Vec<Rewritten>,
    pub outputs: Option<Outputs>,
    pub failures: Vec<(PathBuf, String)>,
    pub phases: Vec<(String, u64)>,
    pub counts: Vec<(String, u64)>,
    pub annotated: Option<AnnotatedRound>,
    pub enters: Vec<(String, u64)>,
}

#[derive(Clone, Debug)]
pub struct AnnotatedRound {
    pub supported: Vec<String>,
    pub roots: Vec<usize>,
}

pub fn bridge_available() -> bool {
    bridge::CLASSES.iter().any(|(name, _)| *name == LOADER)
}

pub fn libjvm_path(java_home: &Path) -> Option<PathBuf> {
    let candidates: &[&[&str]] = if cfg!(windows) {
        &[&["bin", "server", "jvm.dll"], &["bin", "client", "jvm.dll"]]
    } else if cfg!(target_os = "macos") {
        &[
            &["lib", "server", "libjvm.dylib"],
            &["lib", "client", "libjvm.dylib"],
        ]
    } else {
        &[
            &["lib", "server", "libjvm.so"],
            &["lib", "client", "libjvm.so"],
        ]
    };
    candidates
        .iter()
        .map(|parts| parts.iter().fold(java_home.to_path_buf(), |p, c| p.join(c)))
        .find(|p| p.is_file())
}

#[cfg(windows)]
fn load_library(path: &Path) -> Result<libloading::Library, libloading::Error> {
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    unsafe {
        libloading::os::windows::Library::load_with_flags(&path, LOAD_WITH_ALTERED_SEARCH_PATH)
            .map(Into::into)
    }
}

#[cfg(not(windows))]
fn load_library(path: &Path) -> Result<libloading::Library, libloading::Error> {
    unsafe { libloading::Library::new(path) }
}

type CreateJavaVm =
    unsafe extern "system" fn(*mut *mut sys::JavaVM, *mut *mut c_void, *mut c_void) -> sys::jint;

fn create_vm(config: &VmConfig) -> Result<JavaVM, JvmError> {
    let path = libjvm_path(&config.java_home)
        .ok_or_else(|| JvmError::NoLibjvm(config.java_home.clone()))?;
    let library = load_library(&path).map_err(|e| JvmError::Load(e.to_string()))?;
    let library: &'static libloading::Library = Box::leak(Box::new(library));
    let create: libloading::Symbol<'static, CreateJavaVm> = unsafe {
        library
            .get(b"JNI_CreateJavaVM\0")
            .map_err(|e| JvmError::Load(e.to_string()))?
    };
    let strings: Vec<CString> = VM_OPTIONS
        .iter()
        .map(|o| o.to_string())
        .chain(config.options.iter().cloned())
        .filter_map(|o| CString::new(o).ok())
        .collect();
    let mut options: Vec<sys::JavaVMOption> = strings
        .iter()
        .map(|s| sys::JavaVMOption {
            optionString: s.as_ptr() as *mut _,
            extraInfo: std::ptr::null_mut(),
        })
        .collect();
    let mut args = sys::JavaVMInitArgs {
        version: sys::JNI_VERSION_1_8,
        nOptions: options.len() as sys::jint,
        options: options.as_mut_ptr(),
        ignoreUnrecognized: sys::JNI_FALSE,
    };
    let mut vm: *mut sys::JavaVM = std::ptr::null_mut();
    let mut env: *mut c_void = std::ptr::null_mut();
    let code = unsafe { create(&mut vm, &mut env, &mut args as *mut _ as *mut c_void) };
    if code != sys::JNI_OK {
        return Err(JvmError::Create(code));
    }
    unsafe { JavaVM::from_raw(vm) }.map_err(|e| JvmError::Load(e.to_string()))
}

fn java_error(env: &mut JNIEnv, error: jni::errors::Error) -> JvmError {
    if !matches!(error, jni::errors::Error::JavaException) {
        return JvmError::Java(error.to_string());
    }
    let Ok(throwable) = env.exception_occurred() else {
        return JvmError::Java(error.to_string());
    };
    let _ = env.exception_clear();
    let text = env
        .call_method(&throwable, "toString", "()Ljava/lang/String;", &[])
        .and_then(|v| v.l())
        .ok()
        .and_then(|o| {
            let js = JString::from(o);
            unsafe { env.get_string_unchecked(&js) }
                .ok()
                .map(String::from)
        });
    let _ = env.exception_clear();
    JvmError::Java(text.unwrap_or_else(|| error.to_string()))
}

fn native_debug() -> bool {
    std::env::var_os("MERAPI_NATIVE_DEBUG").is_some_and(|value| value != "0")
}

fn native_debug_log(message: &str) {
    if native_debug() {
        eprintln!("merapi-native-debug: {message}");
    }
}

fn string_array<'l>(
    env: &mut JNIEnv<'l>,
    items: &[String],
) -> jni::errors::Result<JObjectArray<'l>> {
    let array = env.new_object_array(items.len() as i32, "java/lang/String", JObject::null())?;
    for (i, item) in items.iter().enumerate() {
        let s = env.new_string(item)?;
        env.set_object_array_element(&array, i as i32, &s)?;
        env.delete_local_ref(s)?;
    }
    Ok(array)
}

fn read_string(env: &mut JNIEnv, object: JObject) -> jni::errors::Result<String> {
    if object.is_null() {
        return Ok(String::new());
    }
    let s = JString::from(object);
    let text = String::from(unsafe { env.get_string_unchecked(&s)? });
    env.delete_local_ref(s)?;
    Ok(text)
}

fn read_strings(env: &mut JNIEnv, object: JObject) -> jni::errors::Result<Vec<String>> {
    if object.is_null() {
        return Ok(Vec::new());
    }
    let array = JObjectArray::from(object);
    let len = env.get_array_length(&array)?;
    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        let item = env.get_object_array_element(&array, i)?;
        out.push(read_string(env, item)?);
    }
    env.delete_local_ref(array)?;
    Ok(out)
}

fn system_loader<'l>(env: &mut JNIEnv<'l>) -> jni::errors::Result<JObject<'l>> {
    env.call_static_method(
        "java/lang/ClassLoader",
        "getSystemClassLoader",
        "()Ljava/lang/ClassLoader;",
        &[],
    )?
    .l()
}

fn define_bridge(env: &mut JNIEnv) -> jni::errors::Result<GlobalRef> {
    let system = system_loader(env)?;
    let loader = bridge_loader(env, &system, &system)?;
    native_debug_log("define_bridge done");
    Ok(loader)
}

fn bridge_loader(
    env: &mut JNIEnv,
    defining: &JObject,
    parent: &JObject,
) -> jni::errors::Result<GlobalRef> {
    let (_, loader_bytes) = bridge::CLASSES
        .iter()
        .find(|(name, _)| *name == LOADER)
        .expect("bridge loader");
    let loader_class = env.define_class(LOADER.replace('.', "/"), defining, loader_bytes)?;
    let rest: Vec<&(&str, &[u8])> = bridge::CLASSES
        .iter()
        .filter(|(name, _)| *name != LOADER)
        .collect();
    let names: Vec<String> = rest.iter().map(|(n, _)| n.to_string()).collect();
    let names = string_array(env, &names)?;
    let bytes = env.new_object_array(rest.len() as i32, "[B", JObject::null())?;
    for (i, (_, data)) in rest.iter().enumerate() {
        let array = env.byte_array_from_slice(data)?;
        env.set_object_array_element(&bytes, i as i32, &array)?;
        env.delete_local_ref(array)?;
    }
    let loader = env.new_object(
        loader_class,
        "(Ljava/lang/ClassLoader;[Ljava/lang/String;[[B)V",
        &[
            JValue::Object(parent),
            JValue::Object(&names),
            JValue::Object(&bytes),
        ],
    )?;
    env.new_global_ref(loader)
}

fn compiler_packages() -> impl Iterator<Item = &'static str> {
    VM_OPTIONS.iter().filter_map(|option| {
        let (_, rest) = option.split_once("jdk.compiler/")?;
        rest.split_once('=').map(|(package, _)| package)
    })
}

static ATTACHED_BRIDGE: OnceLock<Mutex<Option<(usize, i64, GlobalRef)>>> = OnceLock::new();

fn jvm_generation(env: &mut JNIEnv) -> Option<i64> {
    let read = |env: &mut JNIEnv| -> jni::errors::Result<i64> {
        let bean = env
            .call_static_method(
                "java/lang/management/ManagementFactory",
                "getRuntimeMXBean",
                "()Ljava/lang/management/RuntimeMXBean;",
                &[],
            )?
            .l()?;
        let started = env.call_method(&bean, "getStartTime", "()J", &[])?.j()?;
        env.delete_local_ref(bean)?;
        Ok(started)
    };
    match read(env) {
        Ok(value) => Some(value),
        Err(_) => {
            let _ = env.exception_clear();
            None
        }
    }
}

fn attached_bridge(
    env: &mut JNIEnv,
    context: Option<&GlobalRef>,
) -> jni::errors::Result<GlobalRef> {
    let thread = env
        .call_static_method(
            "java/lang/Thread",
            "currentThread",
            "()Ljava/lang/Thread;",
            &[],
        )?
        .l()?;
    let name = env.new_string("merapi-host")?;
    env.call_method(
        &thread,
        "setName",
        "(Ljava/lang/String;)V",
        &[JValue::Object(&name)],
    )?;
    if let Some(context) = context {
        env.call_method(
            &thread,
            "setContextClassLoader",
            "(Ljava/lang/ClassLoader;)V",
            &[JValue::Object(context.as_obj())],
        )?;
    }
    let vm = env.get_java_vm()?;
    let id = vm.get_java_vm_pointer() as usize;
    let generation = jvm_generation(env);
    let cache = ATTACHED_BRIDGE.get_or_init(|| Mutex::new(None));
    let mut held = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(generation) = generation
        && let Some((cached, cached_generation, loader)) = held.as_ref()
        && *cached == id
        && *cached_generation == generation
    {
        return env.new_global_ref(loader.as_obj());
    }
    if generation.is_some()
        && let Some((_, _, old)) = held.take()
    {
        std::mem::forget(old);
    }
    let system = system_loader(env)?;
    let defining = env.new_object(
        "java/security/SecureClassLoader",
        "(Ljava/lang/ClassLoader;)V",
        &[JValue::Object(&system)],
    )?;
    let loader = bridge_loader(env, &defining, &system)?;
    native_debug_log("attached_bridge define_bridge done");
    let bridge = env
        .call_method(
            loader.as_obj(),
            "getUnnamedModule",
            "()Ljava/lang/Module;",
            &[],
        )?
        .l()?;
    let tool = env.find_class("com/sun/tools/javac/api/JavacTool")?;
    native_debug_log("attached_bridge find_class JavacTool done");
    let compiler = env
        .call_method(&tool, "getModule", "()Ljava/lang/Module;", &[])?
        .l()?;
    for package in compiler_packages() {
        let package_name = env.new_string(package)?;
        env.call_method(
            &compiler,
            "implAddOpens",
            "(Ljava/lang/String;Ljava/lang/Module;)V",
            &[JValue::Object(&package_name), JValue::Object(&bridge)],
        )?;
        env.delete_local_ref(package_name)?;
    }
    register_callbacks(env, &loader)?;
    let result = env.new_global_ref(loader.as_obj())?;
    if let Some(generation) = generation {
        *held = Some((id, generation, loader));
    }
    Ok(result)
}

fn load_class<'l>(
    env: &mut JNIEnv<'l>,
    loader: &GlobalRef,
    name: &str,
) -> jni::errors::Result<JClass<'l>> {
    let name = env.new_string(name)?;
    let class = env
        .call_method(
            loader.as_obj(),
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&name)],
        )?
        .l()?;
    Ok(JClass::from(class))
}

fn parse_kind(kind: &str) -> DiagnosticKind {
    match kind {
        "ERROR" => DiagnosticKind::Error,
        "WARNING" => DiagnosticKind::Warning,
        "MANDATORY_WARNING" => DiagnosticKind::MandatoryWarning,
        "NOTE" => DiagnosticKind::Note,
        _ => DiagnosticKind::Other,
    }
}

fn number(text: &str) -> Option<u64> {
    text.parse::<i64>().ok().and_then(|n| u64::try_from(n).ok())
}

fn diagnostics(fields: Vec<String>) -> Vec<HostDiagnostic> {
    fields
        .as_chunks::<10>()
        .0
        .iter()
        .map(|c| HostDiagnostic {
            kind: parse_kind(&c[0]),
            code: c[1].clone(),
            path: (!c[2].is_empty()).then(|| PathBuf::from(&c[2])),
            position: number(&c[3]),
            line: number(&c[4]).filter(|&n| n > 0),
            column: number(&c[5]).filter(|&n| n > 0),
            message: c[6].clone(),
            analysis: c[7] == "analysis",
            options_phase: c[7] == "options",
            javac_key: c[8] == "javac",
            output_mark: c[9].parse().unwrap_or(0),
        })
        .collect()
}

static WORKING_DIR: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

static REHOME_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_working_dir(dir: Option<PathBuf>) {
    REHOME_FAILED.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut slot) = WORKING_DIR.write() {
        *slot = dir;
    }
}

pub fn rehome_failed() -> bool {
    REHOME_FAILED.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(unix))]
fn rehome(_env: &mut JNIEnv, _dir: &Path) -> jni::errors::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn rehome(env: &mut JNIEnv, dir: &Path) -> jni::errors::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let Some(text) = dir.to_str() else {
        return Err(jni::errors::Error::JavaException);
    };
    let file = env.find_class("java/io/File")?;
    let io = env
        .get_static_field(&file, "FS", "Ljava/io/FileSystem;")?
        .l()?;
    let name = env.new_string(text)?;
    env.set_field(&io, "userDir", "Ljava/lang/String;", JValue::Object(&name))?;
    let nio = env
        .call_static_method(
            "java/nio/file/FileSystems",
            "getDefault",
            "()Ljava/nio/file/FileSystem;",
            &[],
        )?
        .l()?;
    let bytes = env.byte_array_from_slice(dir.as_os_str().as_bytes())?;
    env.set_field(&nio, "defaultDirectory", "[B", JValue::Object(&bytes))?;
    env.set_field(
        &nio,
        "needToResolveAgainstDefaultDirectory",
        "Z",
        JValue::Bool(1),
    )?;
    let key = env.new_string("user.dir")?;
    env.call_static_method(
        "java/lang/System",
        "setProperty",
        "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        &[JValue::Object(&key), JValue::Object(&name)],
    )?;
    Ok(())
}

fn run_process(
    env: &mut JNIEnv,
    loader: &GlobalRef,
    request: &HostRequest,
    capture: bool,
    probe: bool,
) -> jni::errors::Result<HostResult> {
    let dir = WORKING_DIR.read().ok().and_then(|d| d.clone());
    if let Some(dir) = dir
        && rehome(env, &dir).is_err()
    {
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        REHOME_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
        return Err(jni::errors::Error::JavaException);
    }
    let host = load_class(env, loader, "org.merapi.bridge.Host")?;
    native_debug_log("run_process load_class Host done");
    let options = string_array(env, &request.options)?;
    let files = string_array(env, &request.files)?;
    let capture_flag = JValue::Bool(u8::from(capture));
    let forward_flag = JValue::Bool(u8::from(capture && forwarding()));
    let result = if probe {
        env.call_static_method(
            host,
            "probe",
            "([Ljava/lang/String;[Ljava/lang/String;ZZ)[Ljava/lang/Object;",
            &[
                JValue::Object(&options),
                JValue::Object(&files),
                capture_flag,
                forward_flag,
            ],
        )?
    } else {
        let names = string_array(env, &request.class_names)?;
        env.call_static_method(
            host,
            "process",
            "([Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;ZZ)[Ljava/lang/Object;",
            &[
                JValue::Object(&options),
                JValue::Object(&files),
                JValue::Object(&names),
                capture_flag,
                forward_flag,
            ],
        )?
    }
    .l()?;
    native_debug_log("run_process Host.process done");
    decode(env, JObjectArray::from(result))
}

fn decode(env: &mut JNIEnv, result: JObjectArray) -> jni::errors::Result<HostResult> {
    let mut parts = Vec::new();
    for i in 0..env.get_array_length(&result)?.clamp(9, 15) {
        parts.push(env.get_object_array_element(&result, i)?);
    }
    let mut parts = parts.into_iter();
    let mut next = || parts.next().unwrap();
    let status = match read_string(env, next())?.as_str() {
        "ok" => HostStatus::Ok,
        "error" => HostStatus::Error,
        "usage" => HostStatus::Usage,
        "syserr" => HostStatus::SysErr,
        "uncaught" => HostStatus::Uncaught,
        "unavailable" => HostStatus::Unavailable,
        "skip" => HostStatus::Skip,
        _ => HostStatus::Abnormal,
    };
    let fields = read_strings(env, next())?;
    let paths = |v: Vec<String>| v.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    let sources = paths(read_strings(env, next())?);
    let classes = paths(read_strings(env, next())?);
    let resources = paths(read_strings(env, next())?);
    let output = read_string(env, next())?;
    let stdout = read_string(env, next())?;
    let rewritten = read_strings(env, next())?;
    let failures = read_strings(env, next())?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (PathBuf::from(&pair[0]), pair[1].clone()))
        .collect();
    let phases = read_numbers(env, parts.next().unwrap_or_else(|| JObject::null()))?;
    let counts = read_numbers(env, parts.next().unwrap_or_else(|| JObject::null()))?;
    let origins = read_origins(env, parts.next().unwrap_or_else(|| JObject::null()))?;
    let outputs = read_outputs(env, parts.next().unwrap_or_else(|| JObject::null()))?;
    let annotated = match parts.next() {
        Some(array) => read_strings(env, array)?,
        None => Vec::new(),
    };
    let enters = read_numbers(env, parts.next().unwrap_or_else(|| JObject::null()))?;
    let annotated = annotated
        .iter()
        .position(String::is_empty)
        .map(|end| AnnotatedRound {
            supported: annotated[..end].to_vec(),
            roots: annotated[end + 1..]
                .iter()
                .filter_map(|index| index.parse().ok())
                .collect(),
        });
    let rewritten = rewritten
        .as_chunks::<2>()
        .0
        .iter()
        .zip(origins.into_iter().chain(std::iter::repeat(Vec::new())))
        .map(|(pair, origins)| Rewritten {
            path: PathBuf::from(&pair[0]),
            text: pair[1].clone(),
            origins,
        })
        .collect();
    Ok(HostResult {
        status,
        diagnostics: diagnostics(fields),
        sources: dedup(sources),
        classes: dedup(classes),
        resources: dedup(resources),
        output,
        stdout,
        rewritten,
        outputs,
        failures,
        phases,
        counts,
        annotated,
        enters,
    })
}

fn read_outputs(env: &mut JNIEnv, object: JObject) -> jni::errors::Result<Option<Outputs>> {
    if object.is_null() {
        return Ok(None);
    }
    let array = JObjectArray::from(object);
    let filter = env.get_object_array_element(&array, 1)?;
    Ok(Some(Outputs {
        outputs: env.new_global_ref(&array)?,
        filter: read_string(env, filter)?,
        attach: None,
    }))
}

fn read_origins(env: &mut JNIEnv, object: JObject) -> jni::errors::Result<Vec<Vec<[i32; 3]>>> {
    if object.is_null() {
        return Ok(Vec::new());
    }
    let array = JObjectArray::from(object);
    let mut out = Vec::new();
    for i in 0..env.get_array_length(&array)? {
        let numbers = JIntArray::from(env.get_object_array_element(&array, i)?);
        let mut values = vec![0; env.get_array_length(&numbers)? as usize];
        env.get_int_array_region(&numbers, 0, &mut values)?;
        env.delete_local_ref(numbers)?;
        out.push(values.as_chunks::<3>().0.to_vec());
    }
    Ok(out)
}

fn read_numbers(env: &mut JNIEnv, object: JObject) -> jni::errors::Result<Vec<(String, u64)>> {
    Ok(read_strings(env, object)?
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|pair| Some((pair[0].clone(), pair[1].parse().ok()?)))
        .collect())
}

fn dedup(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    paths
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .collect()
}

type Job = Box<dyn FnOnce(Result<(&mut JNIEnv, &GlobalRef), JvmError>) + Send>;

struct Host {
    config: VmConfig,
    jobs: Mutex<Sender<Job>>,
}

static HOST: OnceLock<Host> = OnceLock::new();

const HOST_STACK_SIZE: usize = 256 * 1024 * 1024;

fn host(config: &VmConfig) -> &'static Host {
    HOST.get_or_init(|| {
        let (sender, receiver) = channel::<Job>();
        let vm_config = config.clone();
        let spawned = std::thread::Builder::new()
            .name("merapi-jvm".into())
            .stack_size(HOST_STACK_SIZE)
            .spawn(move || {
                let started = if bridge_available() {
                    create_vm(&vm_config)
                } else {
                    Err(JvmError::NoBridge)
                };
                let mut state = started.and_then(|vm| {
                    let vm: &'static JavaVM = Box::leak(Box::new(vm));
                    let _ = VM.set(vm);
                    let mut env = vm
                        .attach_current_thread_permanently()
                        .map_err(|e| JvmError::Java(e.to_string()))?;
                    let loader = define_bridge(&mut env).map_err(|e| java_error(&mut env, e))?;
                    register_callbacks(&mut env, &loader).map_err(|e| java_error(&mut env, e))?;
                    Ok((env, loader))
                });
                for job in receiver {
                    match &mut state {
                        Ok((env, loader)) => job(Ok((env, loader))),
                        Err(e) => job(Err(e.clone())),
                    }
                }
            });
        let (fallback_sender, _) = channel::<Job>();
        Host {
            config: config.clone(),
            jobs: Mutex::new(if spawned.is_ok() {
                sender
            } else {
                fallback_sender
            }),
        }
    })
}

enum Message {
    Early(HostResult),
    Done(Result<HostResult, JvmError>),
}

thread_local! {
    static EARLY: std::cell::RefCell<Option<Sender<Message>>> = const { std::cell::RefCell::new(None) };
}

extern "system" fn early_callback<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    partial: JObjectArray<'l>,
) {
    if let Ok(result) = decode(&mut env, partial) {
        EARLY.with(|slot| {
            if let Some(sender) = slot.borrow().as_ref() {
                let _ = sender.send(Message::Early(result));
            }
        });
    }
}

pub type ErrSink = Box<dyn Fn(&[u8]) + Send + Sync>;

static ERR_SINK: std::sync::RwLock<Option<ErrSink>> = std::sync::RwLock::new(None);

static FORWARDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn forwarding() -> bool {
    FORWARDING.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_err_sink(sink: Option<ErrSink>) {
    FORWARDING.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut slot) = ERR_SINK.write() {
        *slot = sink;
    }
}

extern "system" fn err_callback<'l>(env: JNIEnv<'l>, _class: JClass<'l>, bytes: JByteArray<'l>) {
    let Ok(bytes) = env.convert_byte_array(&bytes) else {
        return;
    };
    if let Ok(slot) = ERR_SINK.read()
        && let Some(sink) = slot.as_ref()
    {
        sink(&bytes);
    }
}

fn register_callbacks(env: &mut JNIEnv, loader: &GlobalRef) -> jni::errors::Result<()> {
    let host = load_class(env, loader, "org.merapi.bridge.Host")?;
    native_debug_log("register_callbacks load_class Host done");
    env.register_native_methods(
        host,
        &[
            jni::NativeMethod {
                name: "early".into(),
                sig: "([Ljava/lang/Object;)V".into(),
                fn_ptr: early_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "err".into(),
                sig: "([B)V".into(),
                fn_ptr: err_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "backup".into(),
                sig: "()J".into(),
                fn_ptr: backup_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "keep".into(),
                sig: "(JLjava/lang/String;)Z".into(),
                fn_ptr: keep_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "restore".into(),
                sig: "(J)V".into(),
                fn_ptr: restore_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "verdict".into(),
                sig: "(Z)V".into(),
                fn_ptr: verdict_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "present".into(),
                sig: "()[Ljava/lang/String;".into(),
                fn_ptr: present_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "stamp".into(),
                sig: "(Ljava/lang/String;)Ljava/lang/String;".into(),
                fn_ptr: stamp_callback as *mut c_void,
            },
            jni::NativeMethod {
                name: "exactPath".into(),
                sig: "(Ljava/lang/String;)Ljava/lang/String;".into(),
                fn_ptr: exact_path_callback as *mut c_void,
            },
        ],
    )?;
    native_debug_log("register_callbacks done");
    Ok(())
}

thread_local! {
    static PRESENT: std::cell::RefCell<Option<std::sync::mpsc::Receiver<Vec<String>>>> = const { std::cell::RefCell::new(None) };
    static VERDICT: std::cell::RefCell<Option<Sender<bool>>> = const { std::cell::RefCell::new(None) };
    static BACKUP: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

extern "system" fn backup_callback<'l>(_env: JNIEnv<'l>, _class: JClass<'l>) -> sys::jlong {
    BACKUP.with(|slot| slot.get()) as sys::jlong
}

extern "system" fn keep_callback<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    id: sys::jlong,
    path: JString<'l>,
) -> sys::jboolean {
    let kept = env
        .get_string(&path)
        .is_ok_and(|path| backup::keep(id as u64, Path::new(&String::from(path))));
    sys::jboolean::from(kept)
}

extern "system" fn restore_callback<'l>(_env: JNIEnv<'l>, _class: JClass<'l>, id: sys::jlong) {
    backup::restore(id as u64);
}

extern "system" fn present_callback<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
) -> sys::jobjectArray {
    let answer = PRESENT.with(|slot| slot.borrow().as_ref().and_then(|r| r.recv().ok()));
    match answer.map(|items| string_array(&mut env, &items)) {
        Some(Ok(array)) => array.into_raw(),
        _ => std::ptr::null_mut(),
    }
}

extern "system" fn stamp_callback<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    path: JString<'l>,
) -> sys::jstring {
    let Ok(path) = env.get_string(&path).map(String::from) else {
        return std::ptr::null_mut();
    };
    match merapi_jimage::file_stamp(Path::new(&path)).map(|stamp| env.new_string(stamp)) {
        Some(Ok(stamp)) => stamp.into_raw(),
        _ => std::ptr::null_mut(),
    }
}

extern "system" fn exact_path_callback<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    path: JString<'l>,
) -> sys::jstring {
    let Ok(path) = env.get_string(&path).map(String::from) else {
        return std::ptr::null_mut();
    };
    match merapi_jimage::exact_path(&path).map(|exact| env.new_string(exact)) {
        Some(Ok(exact)) => exact.into_raw(),
        _ => std::ptr::null_mut(),
    }
}

extern "system" fn verdict_callback<'l>(_env: JNIEnv<'l>, _class: JClass<'l>, host: sys::jboolean) {
    VERDICT.with(|slot| {
        if let Some(sender) = slot.borrow().as_ref() {
            let _ = sender.send(host != 0);
        }
    });
}

pub enum ProbeOutcome {
    Skip(Box<HostResult>),
    Host(Pending),
}

pub struct Probe {
    answer: Option<Sender<Vec<String>>>,
    verdict: std::sync::mpsc::Receiver<bool>,
    pending: Option<Pending>,
    mentioned: bool,
}

impl Probe {
    pub fn mentions(&mut self, mentions: impl FnOnce() -> Vec<String>) -> Option<Pending> {
        if std::mem::replace(&mut self.mentioned, true) {
            return None;
        }
        match self.verdict.try_recv() {
            Ok(true) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return self.pending.take();
            }
            Ok(false) => return None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        if let Some(sender) = &self.answer {
            let _ = sender.send(mentions());
        }
        match self.verdict.recv() {
            Ok(false) => None,
            _ => self.pending.take(),
        }
    }

    pub fn decide(mut self, present: Option<Vec<String>>) -> ProbeOutcome {
        if let Some(pending) = self.mentions(Vec::new) {
            return ProbeOutcome::Host(pending);
        }
        if let Some(sender) = self.answer.take() {
            let _ = sender.send(present.unwrap_or_default());
        }
        let pending = self.pending.take().expect("the probe still holds its job");
        if self.verdict.recv().is_ok() {
            return ProbeOutcome::Host(pending);
        }
        let mut messages = Vec::new();
        for message in pending.receiver.iter() {
            let done = matches!(message, Message::Done(_));
            messages.push(message);
            if done {
                break;
            }
        }
        if let [Message::Done(Ok(result))] = messages.as_slice()
            && result.status == HostStatus::Skip
        {
            let Some(Message::Done(Ok(result))) = messages.pop() else {
                unreachable!()
            };
            return ProbeOutcome::Skip(Box::new(result));
        }
        let (sender, receiver) = channel();
        for message in messages {
            let _ = sender.send(message);
        }
        ProbeOutcome::Host(Pending {
            receiver,
            early: false,
        })
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.answer = None;
        if let Some(pending) = self.pending.take() {
            let _ = pending.wait();
        }
    }
}

pub fn spawn_probe(config: &VmConfig, request: HostRequest, backup: Option<&Backup>) -> Probe {
    let (answer, present) = channel::<Vec<String>>();
    let (verdict, verdicts) = channel::<bool>();
    let pending = spawn(
        config,
        request,
        Some((present, verdict, backup.map_or(0, Backup::id))),
    );
    Probe {
        answer: Some(answer),
        verdict: verdicts,
        pending: Some(pending),
        mentioned: false,
    }
}

pub struct Pending {
    receiver: std::sync::mpsc::Receiver<Message>,
    early: bool,
}

fn stopped() -> JvmError {
    JvmError::Java("the JVM thread stopped".into())
}

impl Pending {
    pub fn wait_front(&mut self) -> Result<HostResult, JvmError> {
        let mut result = match self.receiver.recv() {
            Ok(Message::Early(result)) => {
                self.early = true;
                result
            }
            Ok(Message::Done(result)) => result?,
            Err(_) => return Err(stopped()),
        };
        if let Some(outputs) = &mut result.outputs {
            outputs.attach = ATTACH.with(|slot| slot.borrow().clone());
        }
        Ok(result)
    }

    pub fn has_rest(&self) -> bool {
        self.early
    }

    pub fn wait_rest(self) -> Result<HostResult, JvmError> {
        loop {
            match self.receiver.recv() {
                Ok(Message::Done(result)) => return result,
                Ok(Message::Early(_)) => continue,
                Err(_) => return Err(stopped()),
            }
        }
    }

    pub fn wait(mut self) -> Result<HostResult, JvmError> {
        let mut front = self.wait_front()?;
        if !self.early {
            return Ok(front);
        }
        let rest = self.wait_rest()?;
        front.status = rest.status;
        front.diagnostics.extend(rest.diagnostics);
        front.output.push_str(&rest.output);
        front.stdout.push_str(&rest.stdout);
        front.phases.extend(rest.phases);
        front.counts.extend(rest.counts);
        Ok(front)
    }
}

static EMBEDDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn is_embedded() -> bool {
    EMBEDDED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_embedded() {
    EMBEDDED.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Clone)]
pub struct Attach {
    vm: std::sync::Arc<JavaVM>,
    context: Option<GlobalRef>,
}

impl Attach {
    pub fn new(vm: JavaVM, context: Option<GlobalRef>) -> Attach {
        Attach {
            vm: std::sync::Arc::new(vm),
            context,
        }
    }
}

thread_local! {
    static ATTACH: std::cell::RefCell<Option<Attach>> = const { std::cell::RefCell::new(None) };
}

pub fn set_attach(attach: Option<Attach>) {
    ATTACH.with(|slot| *slot.borrow_mut() = attach);
}

pub fn attach() -> Option<Attach> {
    ATTACH.with(|slot| slot.borrow().clone())
}

pub fn attached() -> bool {
    bridge_available() && ATTACH.with(|slot| slot.borrow().is_some())
}

fn spawn_attached(attach: Attach, job: Job) {
    let slot = std::sync::Arc::new(Mutex::new(Some(job)));
    let taken = slot.clone();
    let spawned = std::thread::Builder::new()
        .name("merapi-host".into())
        .stack_size(HOST_STACK_SIZE)
        .spawn(move || {
            let Some(job) = taken.lock().unwrap().take() else {
                return;
            };
            let Attach { vm, context } = attach;
            let mut guard = match vm.attach_current_thread() {
                Ok(guard) => guard,
                Err(error) => return job(Err(JvmError::Attach(error.to_string()))),
            };
            let env: &mut JNIEnv = &mut guard;
            let loader = env
                .with_local_frame(32, |env| attached_bridge(env, context.as_ref()))
                .map_err(|e| match java_error(env, e) {
                    JvmError::Java(message) => JvmError::Attach(message),
                    other => other,
                });
            drop(context);
            match loader {
                Ok(loader) => job(Ok((env, &loader))),
                Err(error) => job(Err(error)),
            }
        });
    if let Err(error) = spawned
        && let Some(job) = slot.lock().unwrap().take()
    {
        job(Err(JvmError::Attach(error.to_string())));
    }
}

pub fn spawn_process(config: &VmConfig, request: HostRequest) -> Pending {
    spawn(config, request, None)
}

type ProbeChannels = (std::sync::mpsc::Receiver<Vec<String>>, Sender<bool>, u64);

fn spawn(config: &VmConfig, request: HostRequest, probe: Option<ProbeChannels>) -> Pending {
    let (reply, receiver) = channel();
    let embedded = EMBEDDED.load(std::sync::atomic::Ordering::Relaxed);
    let job: Job = Box::new(move |state| {
        EARLY.with(|slot| *slot.borrow_mut() = Some(reply.clone()));
        let probing = probe.is_some();
        if let Some((present, verdict, backup)) = probe {
            BACKUP.with(|slot| slot.set(backup));
            PRESENT.with(|slot| *slot.borrow_mut() = Some(present));
            VERDICT.with(|slot| *slot.borrow_mut() = Some(verdict));
        }
        let result = state.and_then(|(env, loader)| {
            env.with_local_frame(64, |env| {
                Ok::<_, jni::errors::Error>(run_process(env, loader, &request, !embedded, probing))
            })
            .map_err(|e| JvmError::Java(e.to_string()))
            .and_then(|r| r.map_err(|e| java_error(env, e)))
        });
        PRESENT.with(|slot| *slot.borrow_mut() = None);
        VERDICT.with(|slot| *slot.borrow_mut() = None);
        BACKUP.with(|slot| slot.set(0));
        EARLY.with(|slot| *slot.borrow_mut() = None);
        let _ = reply.send(Message::Done(result));
    });
    if embedded {
        match ATTACH.with(|slot| slot.borrow().clone()) {
            Some(attach) if bridge_available() => spawn_attached(attach, job),
            Some(_) => job(Err(JvmError::Attach(JvmError::NoBridge.to_string()))),
            None => job(Err(JvmError::Embedded)),
        }
        return Pending {
            receiver,
            early: false,
        };
    }
    let host = host(config);
    if host.config != *config {
        job(Err(JvmError::Reconfigured));
    } else {
        let _ = host.jobs.lock().unwrap().send(job);
    }
    Pending {
        receiver,
        early: false,
    }
}

static VM: OnceLock<&'static JavaVM> = OnceLock::new();

pub fn archive_draft(archive: &Path) -> PathBuf {
    let mut name = archive.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(name)
}

pub fn exit_process(code: i32) {
    let Some(host) = HOST.get() else {
        return;
    };
    let (done, wait) = channel::<()>();
    let archive = host.config.dump_archive.clone();
    let job: Job = Box::new(move |state| {
        if let Ok((env, _)) = state {
            if let Some(archive) = archive
                && let Some(vm) = VM.get()
            {
                let destroyed = unsafe { vm.destroy() };
                let draft = archive_draft(&archive);
                if destroyed.is_ok() && std::fs::rename(&draft, &archive).is_ok() {
                    let _ = done.send(());
                    return;
                }
                let _ = std::fs::remove_file(&draft);
                let _ = done.send(());
                return;
            }
            let _ =
                env.call_static_method("java/lang/System", "exit", "(I)V", &[JValue::Int(code)]);
        }
        let _ = done.send(());
    });
    if host.jobs.lock().unwrap().send(job).is_ok() {
        let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
    }
}

pub fn process(config: &VmConfig, request: HostRequest) -> Result<HostResult, JvmError> {
    spawn_process(config, request).wait()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libjvm_layouts() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(libjvm_path(dir.path()), None);
        let server = if cfg!(windows) {
            dir.path().join("bin").join("server").join("jvm.dll")
        } else if cfg!(target_os = "macos") {
            dir.path().join("lib").join("server").join("libjvm.dylib")
        } else {
            dir.path().join("lib").join("server").join("libjvm.so")
        };
        std::fs::create_dir_all(server.parent().unwrap()).unwrap();
        std::fs::write(&server, b"").unwrap();
        assert_eq!(libjvm_path(dir.path()), Some(server));
    }

    #[test]
    fn diagnostic_records() {
        let fields: Vec<String> = [
            "ERROR",
            "compiler.err.proc.messager",
            "/p/A.java",
            "12",
            "2",
            "5",
            "boom",
            "analysis",
            "other",
            "0",
            "NOTE",
            "compiler.note.proc.messager",
            "",
            "-1",
            "-1",
            "-1",
            "hello",
            "front",
            "javac",
            "17",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let parsed = diagnostics(fields);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].kind, DiagnosticKind::Error);
        assert_eq!(parsed[0].path.as_deref(), Some(Path::new("/p/A.java")));
        assert_eq!(parsed[0].position, Some(12));
        assert_eq!(parsed[1].path, None);
        assert_eq!(parsed[1].position, None);
        assert_eq!(parsed[1].line, None);
    }
}
