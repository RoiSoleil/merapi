use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::sync::{Arc, RwLock};

type Vars = Arc<HashMap<OsString, OsString>>;

static OVERRIDE: RwLock<Option<Vars>> = RwLock::new(None);

pub fn var_os(name: impl AsRef<OsStr>) -> Option<OsString> {
    let name = name.as_ref();
    match OVERRIDE.read().ok().and_then(|vars| vars.clone()) {
        Some(vars) => vars.get(name).cloned(),
        None => std::env::var_os(name),
    }
}

pub(crate) fn set_override(vars: Option<HashMap<OsString, OsString>>) {
    if let Ok(mut slot) = OVERRIDE.write() {
        *slot = vars.map(Arc::new);
    }
}
