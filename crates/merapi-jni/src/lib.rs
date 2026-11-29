use jni::JNIEnv;
use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::sys::jobjectArray;
use merapi_diag::{Collected, Severity};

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
) -> merapi_driver::ApiResult {
    merapi_jvm::set_embedded();
    let run = std::thread::Builder::new()
        .name("merapi".to_string())
        .stack_size(merapi_driver::MAIN_STACK_SIZE)
        .spawn(move || merapi_driver::run_api("javac", args, java_home, listener))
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
        out.push(String::from(env.get_string(&item)?));
        env.delete_local_ref(item)?;
    }
    Ok(out)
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

fn call(
    env: &mut JNIEnv,
    args: &JObjectArray,
    java_home: &JString,
    listener: bool,
) -> jni::errors::Result<jobjectArray> {
    let args = strings(env, args)?;
    let home = if java_home.is_null() {
        None
    } else {
        Some(std::path::PathBuf::from(String::from(
            env.get_string(java_home)?,
        )))
    };
    let result = compile(args, home, listener);
    let out = env.new_object_array(4, "java/lang/Object", JObject::null())?;
    let exit = env.new_string(result.exit.to_string())?;
    env.set_object_array_element(&out, 0, &exit)?;
    let stdout = env.new_string(&result.stdout)?;
    env.set_object_array_element(&out, 1, &stdout)?;
    let stderr = env.new_string(&result.stderr)?;
    env.set_object_array_element(&out, 2, &stderr)?;
    let diagnostics = string_array(env, &fields(&result.diagnostics))?;
    env.set_object_array_element(&out, 3, &diagnostics)?;
    Ok(out.into_raw())
}

fn boundary<T>(
    env: &mut JNIEnv,
    body: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>,
    none: T,
) -> T {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(env)));
    let message = match outcome {
        Ok(Ok(value)) => return value,
        Ok(Err(jni::errors::Error::JavaException)) => return none,
        Ok(Err(error)) => error.to_string(),
        Err(payload) => format!("Merapi stopped unexpectedly: {}", panic_text(&*payload)),
    };
    let _ = env.throw_new("java/lang/IllegalStateException", message);
    none
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_merapi_api_MerapiNative_compile<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    args: JObjectArray<'l>,
    java_home: JString<'l>,
    listener: jni::sys::jboolean,
) -> jobjectArray {
    boundary(
        &mut env,
        |env| call(env, &args, &java_home, listener != 0),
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
            match merapi_driver::check_options(args) {
                Some(error) => Ok(env.new_string(error)?.into_raw()),
                None => Ok(std::ptr::null_mut()),
            }
        },
        std::ptr::null_mut(),
    )
}
