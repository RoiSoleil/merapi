#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let mut args = std::env::args_os();
    let program = args
        .next()
        .map(|program| program.to_string_lossy().into_owned())
        .unwrap_or_else(|| "merapi".to_string());
    let mut converted = Vec::new();
    for arg in args {
        match arg.into_string() {
            Ok(arg) => converted.push(arg),
            Err(arg) => {
                eprint!(
                    "error: invalid argument encoding: {}{}",
                    arg.to_string_lossy(),
                    merapi_diag::LINE_SEPARATOR
                );
                let mode = merapi_driver::mode_from_program(&program);
                std::process::exit(merapi_driver::ExitCode::CommandLine.code(mode));
            }
        }
    }
    #[cfg(unix)]
    {
        if let Some(stem) = std::env::var_os(merapi_driver::daemon::SERVE) {
            std::process::exit(merapi_driver::daemon::serve(stem.into()));
        }
        if let Some(code) = merapi_driver::daemon::client(&program, &converted) {
            std::process::exit(code);
        }
    }
    let code = std::thread::Builder::new()
        .name("merapi".to_string())
        .stack_size(merapi_driver::MAIN_STACK_SIZE)
        .spawn(move || merapi_driver::main_with_std(&program, converted))
        .ok()
        .and_then(|handle| handle.join().ok())
        .unwrap_or(4);
    merapi_jvm::exit_process(code);
    std::process::exit(code);
}
