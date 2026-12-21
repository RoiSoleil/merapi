use jni::JNIEnv;
use jni::objects::{
    GlobalRef, JClass, JMethodID, JObject, JObjectArray, JStaticMethodID, JString, JThrowable,
    JValue,
};
use jni::signature::ReturnType;
use jni::sys::jobjectArray;
use merapi_diag::{Collected, Severity};

#[cfg(not(target_os = "macos"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(target_os = "macos")]
#[global_allocator]
static GLOBAL: std::alloc::System = std::alloc::System;

pub const API_JAR: &str = env!("MERAPI_API_JAR");

fn severity(d: &Collected) -> &'static str {
    match d.severity {
        Severity::Error => "error",
        Severity::Warning if d.mandatory => "mandatory_warning",
        Severity::Warning => "warning",
        Severity::Info | Severity::Note => "note",
    }
}

fn number(n: Option<u32>) -> String {
    n.map_or_else(|| "-1".to_string(), |n| n.to_string())
}

pub fn fields(diagnostics: &[Collected]) -> Vec<String> {
    let mut out = Vec::with_capacity(diagnostics.len() * 8);
    for d in diagnostics {
        out.push(severity(d).to_string());
        out.push(d.code.to_string());
        out.push(d.message.clone());
        out.push(
            d.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        );
        out.push(number(d.start));
        out.push(number(d.end));
        out.push(number(d.line));
        out.push(number(d.column));
    }
    out
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_string())
}

pub fn compile(
    args: Vec<String>,
    java_home: Option<std::path::PathBuf>,
    listener: bool,
    attach: Option<merapi_jvm::Attach>,
    task: bool,
) -> merapi_driver::ApiResult {
    merapi_jvm::set_embedded();
    let jobs = merapi_driver::requested_jobs("javac", &args);
    let run = std::thread::Builder::new()
        .name("merapi".to_string())
        .stack_size(merapi_driver::MAIN_STACK_SIZE)
        .spawn(move || {
            merapi_driver::in_own_pool_with(jobs, move || {
                struct Detach;
                impl Drop for Detach {
                    fn drop(&mut self) {
                        merapi_jvm::set_attach(None);
                    }
                }
                merapi_jvm::set_attach(attach);
                let _detach = Detach;
                let result = merapi_driver::run_api("javac", args, java_home, listener, task);
                if native_debug() {
                    native_debug_log(&format!(
                        "MerapiNative.compile run_api returned exit={} stdout_len={} stderr_len={} diagnostics={}",
                        result.exit,
                        result.stdout.len(),
                        result.stderr.len(),
                        result.diagnostics.len()
                    ));
                }
                result
            })
        })
        .map_err(|e| e.to_string())
        .and_then(|handle| handle.join().map_err(|p| panic_text(&*p)));
    run.unwrap_or_else(|reason| merapi_driver::ApiResult {
        exit: 4,
        stdout: String::new(),
        stderr: format!("error: Merapi stopped unexpectedly: {reason}\n"),
        diagnostics: Vec::new(),
    })
}

fn strings(env: &mut JNIEnv, array: &JObjectArray) -> jni::errors::Result<Vec<String>> {
    let len = env.get_array_length(array)?;
    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        let item = JString::from(env.get_object_array_element(array, i)?);
        out.push(String::from(unsafe { env.get_string_unchecked(&item)? }));
        env.delete_local_ref(item)?;
    }
    Ok(out)
}

fn object_array<'l>(
    env: &mut JNIEnv<'l>,
    length: i32,
    class: Option<&GlobalRef>,
    name: &str,
) -> jni::errors::Result<JObjectArray<'l>> {
    match class {
        Some(class) => env.new_object_array(length, class, JObject::null()),
        None => env.new_object_array(length, name, JObject::null()),
    }
}

fn string_array<'l>(
    env: &mut JNIEnv<'l>,
    items: &[String],
) -> jni::errors::Result<JObjectArray<'l>> {
    let array = object_array(
        env,
        items.len() as i32,
        cached_thread().map(|cached| &cached.string_class),
        "java/lang/String",
    )?;
    for (i, item) in items.iter().enumerate() {
        let s = env.new_string(item)?;
        env.set_object_array_element(&array, i as i32, &s)?;
        env.delete_local_ref(s)?;
    }
    Ok(array)
}

struct CachedThread {
    thread: GlobalRef,
    current_thread: JStaticMethodID,
    context_loader: JMethodID,
    illegal_state: GlobalRef,
    object_class: GlobalRef,
    string_class: GlobalRef,
}

static CACHED_THREAD: std::sync::OnceLock<Option<CachedThread>> = std::sync::OnceLock::new();

fn cached_thread() -> Option<&'static CachedThread> {
    CACHED_THREAD.get().and_then(|value| value.as_ref())
}

fn warm_cache(env: &mut JNIEnv) {
    if CACHED_THREAD.get().is_some() {
        return;
    }
    let value: jni::errors::Result<CachedThread> = (|| {
        let thread = env.find_class("java/lang/Thread")?;
        let current_thread =
            env.get_static_method_id(&thread, "currentThread", "()Ljava/lang/Thread;")?;
        let context_loader = env.get_method_id(
            &thread,
            "getContextClassLoader",
            "()Ljava/lang/ClassLoader;",
        )?;
        let thread = env.new_global_ref(thread)?;
        let illegal_state = env.find_class("java/lang/IllegalStateException")?;
        let illegal_state = env.new_global_ref(illegal_state)?;
        let object_class = env.find_class("java/lang/Object")?;
        let object_class = env.new_global_ref(object_class)?;
        let string_class = env.find_class("java/lang/String")?;
        let string_class = env.new_global_ref(string_class)?;
        Ok(CachedThread {
            thread,
            current_thread,
            context_loader,
            illegal_state,
            object_class,
            string_class,
        })
    })();
    match value {
        Ok(value) => {
            let _ = CACHED_THREAD.set(Some(value));
        }
        Err(error) => {
            let _ = env.exception_clear();
            native_debug_log(&format!("MerapiNative warmup failed: {error}"));
            let _ = CACHED_THREAD.set(None);
        }
    }
}

fn context_loader(env: &mut JNIEnv) -> jni::errors::Result<Option<jni::objects::GlobalRef>> {
    native_debug_log("MerapiNative.compile context_loader thread start");
    let thread = match cached_thread() {
        Some(cached) => unsafe {
            env.call_static_method_unchecked(
                &cached.thread,
                cached.current_thread,
                ReturnType::Object,
                &[],
            )
        }?
        .l()?,
        None => env
            .call_static_method(
                "java/lang/Thread",
                "currentThread",
                "()Ljava/lang/Thread;",
                &[],
            )?
            .l()?,
    };
    native_debug_log("MerapiNative.compile context_loader thread done");
    let loader = match cached_thread() {
        Some(cached) => unsafe {
            env.call_method_unchecked(&thread, cached.context_loader, ReturnType::Object, &[])
        }?
        .l()?,
        None => env
            .call_method(
                &thread,
                "getContextClassLoader",
                "()Ljava/lang/ClassLoader;",
                &[],
            )?
            .l()?,
    };
    native_debug_log("MerapiNative.compile context_loader loader done");
    if loader.is_null() {
        return Ok(None);
    }
    env.new_global_ref(loader).map(Some)
}

fn debug_string(env: &JNIEnv, value: &JString, show_value: bool) -> String {
    if value.is_null() {
        return format!("ptr={:p} null", value.as_raw());
    }
    match unsafe { env.get_string_unchecked(value) } {
        Ok(text) => {
            let len = text.to_bytes().len();
            if show_value {
                format!(
                    "ptr={:p} len={len} value={:?}",
                    value.as_raw(),
                    String::from(text)
                )
            } else {
                format!("ptr={:p} len={len}", value.as_raw())
            }
        }
        Err(error) => {
            let _ = env.exception_clear();
            format!("ptr={:p} error={error}", value.as_raw())
        }
    }
}

fn debug_element(env: &mut JNIEnv, out: &JObjectArray, index: i32) -> String {
    match env.get_object_array_element(out, index) {
        Ok(item) => {
            if item.is_null() {
                let _ = env.delete_local_ref(item);
                return "null".to_string();
            }
            let item = JString::from(item);
            let text = debug_string(env, &item, index == 0);
            let _ = env.delete_local_ref(item);
            text
        }
        Err(error) => {
            let _ = env.exception_clear();
            format!("error={error}")
        }
    }
}

fn debug_diagnostics_element(env: &mut JNIEnv, out: &JObjectArray) -> String {
    match env.get_object_array_element(out, 3) {
        Ok(item) => {
            if item.is_null() {
                let _ = env.delete_local_ref(item);
                return "null".to_string();
            }
            let item = JObjectArray::from(item);
            let text = match env.get_array_length(&item) {
                Ok(len) => format!("ptr={:p} len={len}", item.as_raw()),
                Err(error) => {
                    let _ = env.exception_clear();
                    format!("ptr={:p} error={error}", item.as_raw())
                }
            };
            let _ = env.delete_local_ref(item);
            text
        }
        Err(error) => {
            let _ = env.exception_clear();
            format!("error={error}")
        }
    }
}

fn call(
    env: &mut JNIEnv,
    args: &JObjectArray,
    java_home: &JString,
    listener: bool,
    attach: bool,
    task: bool,
) -> jni::errors::Result<jobjectArray> {
    native_debug_log("MerapiNative.compile call strings start");
    let args = strings(env, args)?;
    native_debug_log("MerapiNative.compile call strings done");
    warm_cache(env);
    let attach = if attach {
        native_debug_log("MerapiNative.compile call attach start");
        let attach = Some(merapi_jvm::Attach::new(
            env.get_java_vm()?,
            context_loader(env)?,
        ));
        native_debug_log("MerapiNative.compile call attach done");
        attach
    } else {
        None
    };
    let home = if java_home.is_null() {
        None
    } else {
        Some(std::path::PathBuf::from(String::from(unsafe {
            env.get_string_unchecked(java_home)?
        })))
    };
    let held = attach.clone();
    native_debug_log("MerapiNative.compile call strings/context_loader done");
    let result = compile(args, home, listener, attach, task);
    native_debug_log("MerapiNative.compile call compile done");
    drop(held);
    let diag_fields = fields(&result.diagnostics);
    let out = object_array(
        env,
        4,
        cached_thread().map(|cached| &cached.object_class),
        "java/lang/Object",
    )?;
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call result array created exit={} stdout_len={} stderr_len={} diagnostics={} fields={} listener={listener} task={task} out_ptr={:p}",
            result.exit,
            result.stdout.len(),
            result.stderr.len(),
            result.diagnostics.len(),
            diag_fields.len(),
            out.as_raw()
        ));
    }
    let exit_text = result.exit.to_string();
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call exit source value={exit_text:?}"
        ));
    }
    let exit = env.new_string(&exit_text)?;
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call exit created local={}",
            debug_string(env, &exit, true)
        ));
    }
    env.set_object_array_element(&out, 0, &exit)?;
    native_debug_log("MerapiNative.compile call exit stored");
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call exit set local={} elem0={}",
            debug_string(env, &exit, true),
            debug_element(env, &out, 0)
        ));
    }
    let stdout = env.new_string(&result.stdout)?;
    env.set_object_array_element(&out, 1, &stdout)?;
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call stdout set local={} elem0={} elem1={}",
            debug_string(env, &stdout, false),
            debug_element(env, &out, 0),
            debug_element(env, &out, 1)
        ));
    }
    let stderr = env.new_string(&result.stderr)?;
    env.set_object_array_element(&out, 2, &stderr)?;
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call stderr set local={} elem0={} elem1={} elem2={}",
            debug_string(env, &stderr, false),
            debug_element(env, &out, 0),
            debug_element(env, &out, 1),
            debug_element(env, &out, 2)
        ));
    }
    let diagnostics = string_array(env, &diag_fields)?;
    env.set_object_array_element(&out, 3, &diagnostics)?;
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call diagnostics set diagnostics_ptr={:p} elem0={} elem1={} elem2={} elem3={}",
            diagnostics.as_raw(),
            debug_element(env, &out, 0),
            debug_element(env, &out, 1),
            debug_element(env, &out, 2),
            debug_diagnostics_element(env, &out)
        ));
    }
    if native_debug() {
        native_debug_log(&format!(
            "MerapiNative.compile call readback done exit_rust={} stdout_len={} stderr_len={} elem0={} elem1={} elem2={} elem3={}",
            result.exit,
            result.stdout.len(),
            result.stderr.len(),
            debug_element(env, &out, 0),
            debug_element(env, &out, 1),
            debug_element(env, &out, 2),
            debug_diagnostics_element(env, &out)
        ));
    }
    native_debug_log("MerapiNative.compile call result array done");
    Ok(out.into_raw())
}

fn native_debug() -> bool {
    std::env::var_os("MERAPI_NATIVE_DEBUG").is_some_and(|value| value != "0")
}

fn native_debug_log(message: &str) {
    if native_debug() {
        eprintln!("merapi-native-debug: {message}");
    }
}

fn pending_exception_text(env: &mut JNIEnv) -> String {
    let fallback = jni::errors::Error::JavaException.to_string();
    let Ok(throwable) = env.exception_occurred() else {
        let _ = env.exception_clear();
        return fallback;
    };
    let _ = env.exception_clear();
    let class_name = env.get_object_class(&throwable).ok().and_then(|c| {
        env.call_method(&c, "getName", "()Ljava/lang/String;", &[])
            .and_then(|v| v.l())
            .ok()
            .and_then(|o| {
                let js = JString::from(o);
                unsafe { env.get_string_unchecked(&js) }
                    .ok()
                    .map(String::from)
            })
    });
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
    text.or_else(|| class_name.map(|n| format!("pending JNI exception of class {n}")))
        .unwrap_or(fallback)
}

fn boundary<T>(
    env: &mut JNIEnv,
    body: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>,
    none: T,
) -> T {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(env)));
    let message = match outcome {
        Ok(Ok(value)) => return value,
        Ok(Err(jni::errors::Error::JavaException)) => {
            let text = pending_exception_text(env);
            native_debug_log(&format!("boundary pending JNI exception: {text}"));
            text
        }
        Ok(Err(error)) => error.to_string(),
        Err(payload) => format!("Merapi stopped unexpectedly: {}", panic_text(&*payload)),
    };
    if let Some(cached) = cached_thread()
        && throw_cached(env, cached, &message)
    {
        return none;
    }
    let _ = env.exception_clear();
    let _ = env.throw_new("java/lang/IllegalStateException", message);
    none
}

fn throw_cached(env: &mut JNIEnv, cached: &CachedThread, message: &str) -> bool {
    let text = match env.new_string(message) {
        Ok(text) => text,
        Err(_) => return false,
    };
    let object = match env.new_object(
        &cached.illegal_state,
        "(Ljava/lang/String;)V",
        &[JValue::Object(&text)],
    ) {
        Ok(object) => object,
        Err(_) => {
            let _ = env.delete_local_ref(text);
            return false;
        }
    };
    let _ = env.delete_local_ref(text);
    let throwable = JThrowable::from(object);
    let thrown = env.throw(&throwable).is_ok();
    let _ = env.delete_local_ref(JObject::from(throwable));
    thrown
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct DlInfo {
    dli_fname: *const std::ffi::c_char,
    dli_fbase: *mut std::ffi::c_void,
    dli_sname: *const std::ffi::c_char,
    dli_saddr: *mut std::ffi::c_void,
}

#[cfg(target_os = "macos")]
#[inline(never)]
fn image_marker() {}

#[cfg(target_os = "macos")]
fn image_of(addr: *const std::ffi::c_void) -> Option<(String, *mut std::ffi::c_void)> {
    unsafe extern "C" {
        fn dladdr(addr: *const std::ffi::c_void, info: *mut DlInfo) -> std::ffi::c_int;
    }
    unsafe {
        let mut info = DlInfo {
            dli_fname: std::ptr::null(),
            dli_fbase: std::ptr::null_mut(),
            dli_sname: std::ptr::null(),
            dli_saddr: std::ptr::null_mut(),
        };
        if dladdr(addr, &mut info) == 0 || info.dli_fname.is_null() {
            return None;
        }
        let fname = std::ffi::CStr::from_ptr(info.dli_fname)
            .to_string_lossy()
            .into_owned();
        Some((fname, info.dli_fbase))
    }
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(
    _vm: *mut jni::sys::JavaVM,
    _reserved: *mut std::ffi::c_void,
) -> jni::sys::jint {
    unsafe extern "C" {
        fn dladdr(addr: *const std::ffi::c_void, info: *mut DlInfo) -> std::ffi::c_int;
        fn dlopen(
            filename: *const std::ffi::c_char,
            flag: std::ffi::c_int,
        ) -> *mut std::ffi::c_void;
        fn dlerror() -> *mut std::ffi::c_char;
        fn dlsym(
            handle: *mut std::ffi::c_void,
            symbol: *const std::ffi::c_char,
        ) -> *mut std::ffi::c_void;
        fn _dyld_image_count() -> std::ffi::c_uint;
        fn _dyld_get_image_header(image_index: std::ffi::c_uint) -> *const std::ffi::c_void;
        fn _dyld_get_image_name(image_index: std::ffi::c_uint) -> *const std::ffi::c_char;
    }
    unsafe {
        let debug = native_debug();
        let mut info = DlInfo {
            dli_fname: std::ptr::null(),
            dli_fbase: std::ptr::null_mut(),
            dli_sname: std::ptr::null(),
            dli_saddr: std::ptr::null_mut(),
        };
        let found = dladdr(JNI_OnLoad as *const std::ffi::c_void, &mut info);
        let fname = if info.dli_fname.is_null() {
            "<null>".to_string()
        } else {
            std::ffi::CStr::from_ptr(info.dli_fname)
                .to_string_lossy()
                .into_owned()
        };
        let mut dyld_name: *const std::ffi::c_char = std::ptr::null();
        let mut dyld_index: u32 = u32::MAX;
        if found != 0 && !info.dli_fbase.is_null() {
            for index in 0.._dyld_image_count() {
                if std::ptr::eq(_dyld_get_image_header(index), info.dli_fbase) {
                    dyld_name = _dyld_get_image_name(index);
                    dyld_index = index;
                    break;
                }
            }
        }
        let dyld_text = if dyld_name.is_null() {
            "<null>".to_string()
        } else {
            std::ffi::CStr::from_ptr(dyld_name)
                .to_string_lossy()
                .into_owned()
        };
        if debug {
            eprintln!(
                "merapi-native-debug: JNI_OnLoad dladdr={found} fname={fname} fbase={:p} dyld_index={dyld_index} dyld_name={dyld_text}",
                info.dli_fbase
            );
        }
        if found != 0 && !info.dli_fname.is_null() {
            let mut candidates: Vec<(&str, *const std::ffi::c_char)> = Vec::new();
            if !dyld_name.is_null() {
                candidates.push(("dyld", dyld_name));
            }
            if dyld_text != fname {
                candidates.push(("dladdr", info.dli_fname));
            }
            let mut pinned = false;
            let attached = |handle: *mut std::ffi::c_void| {
                if handle.is_null() {
                    return false;
                }
                let sym = dlsym(handle, c"JNI_OnLoad".as_ptr());
                if sym.is_null() {
                    return false;
                }
                let mut sinfo = DlInfo {
                    dli_fname: std::ptr::null(),
                    dli_fbase: std::ptr::null_mut(),
                    dli_sname: std::ptr::null(),
                    dli_saddr: std::ptr::null_mut(),
                };
                dladdr(sym.cast_const(), &mut sinfo) != 0
                    && std::ptr::eq(sinfo.dli_fbase.cast_const(), info.dli_fbase.cast_const())
            };
            for (label, path) in candidates {
                if pinned {
                    break;
                }
                let probe = dlopen(path, 0x2 | 0x80 | 0x10);
                let probe_attached = attached(probe);
                if debug {
                    eprintln!(
                        "merapi-native-debug: JNI_OnLoad dlopen via={label} path={} flags=0x92 attached={probe_attached} handle={probe:p}",
                        std::ffi::CStr::from_ptr(path).to_string_lossy()
                    );
                }
                if probe_attached {
                    let handle = dlopen(path, 0x2 | 0x80);
                    pinned = !handle.is_null() && attached(handle);
                    if debug {
                        let error = if handle.is_null() {
                            let text = dlerror();
                            if text.is_null() {
                                "<no dlerror>".to_string()
                            } else {
                                std::ffi::CStr::from_ptr(text)
                                    .to_string_lossy()
                                    .into_owned()
                            }
                        } else {
                            String::new()
                        };
                        eprintln!(
                            "merapi-native-debug: JNI_OnLoad dlopen via={label} path={} flags=0x82 handle={handle:p} attached={pinned} error={error}",
                            std::ffi::CStr::from_ptr(path).to_string_lossy()
                        );
                    }
                }
            }
            if debug {
                eprintln!("merapi-native-debug: JNI_OnLoad pinned={pinned}");
            }
        }
    }
    jni::sys::JNI_VERSION_1_8
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnUnload(_vm: *mut jni::sys::JavaVM, _reserved: *mut std::ffi::c_void) {
    if native_debug() {
        match image_of(JNI_OnUnload as *const std::ffi::c_void) {
            Some((fname, fbase)) => {
                eprintln!("merapi-native-debug: JNI_OnUnload fname={fname} fbase={fbase:p}");
            }
            None => {
                eprintln!("merapi-native-debug: JNI_OnUnload dladdr failed");
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_merapi_api_MerapiNative_compile<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    args: JObjectArray<'l>,
    java_home: JString<'l>,
    listener: jni::sys::jboolean,
    attach: jni::sys::jboolean,
    task: jni::sys::jboolean,
) -> jobjectArray {
    #[cfg(target_os = "macos")]
    if native_debug() {
        match image_of(image_marker as *const std::ffi::c_void) {
            Some((fname, fbase)) => {
                eprintln!(
                    "merapi-native-debug: MerapiNative.compile executing image fname={fname} fbase={fbase:p}"
                );
            }
            None => {
                eprintln!("merapi-native-debug: MerapiNative.compile dladdr failed");
            }
        }
    }
    boundary(
        &mut env,
        |env| {
            call(
                env,
                &args,
                &java_home,
                listener != 0,
                attach != 0,
                task != 0,
            )
        },
        std::ptr::null_mut(),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_merapi_api_MerapiNative_checkOptions<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    args: JObjectArray<'l>,
) -> jni::sys::jstring {
    boundary(
        &mut env,
        |env| {
            let args = strings(env, &args)?;
            warm_cache(env);
            match merapi_driver::check_options(args) {
                Some(error) => Ok(env.new_string(error)?.into_raw()),
                None => Ok(std::ptr::null_mut()),
            }
        },
        std::ptr::null_mut(),
    )
}
