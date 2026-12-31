mod catalog;
mod diagnostic;
mod emitter;
pub mod messages;
mod misc;
pub mod names;
mod platform;
mod render;

pub use catalog::{
    MessageKey, format_message, format_raw, raw_fragment_ref, raw_kind_name, raw_position,
    raw_reason,
};
pub use diagnostic::{Diagnostic, Label, Severity};
pub use emitter::{Collected, Emitter, Format, Layout, Mode};
pub use platform::{
    LINE_SEPARATOR, display_path, display_path_str, platform_lines, windows_path_string,
    with_line_separator, without_line_separator,
};
