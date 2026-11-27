use crate::emitter::Mode;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MessageKey {
    pub code: &'static str,
    pub merapi: &'static str,
    pub javac: &'static str,
    pub ecj: &'static str,
}

impl MessageKey {
    pub fn template(&self, mode: Mode) -> &'static str {
        match mode {
            Mode::Merapi => self.merapi,
            Mode::Javac => self.javac,
            Mode::Ecj => self.ecj,
        }
    }
}

pub(crate) fn format_message(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after
            .find('}')
            .and_then(|end| Some((end, after[..end].parse::<usize>().ok()?)))
        {
            Some((end, index)) => {
                if let Some(arg) = args.get(index) {
                    out.push_str(arg);
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::format_message;

    #[test]
    fn placeholders() {
        let args = vec!["-foo".to_string(), "x".to_string()];
        assert_eq!(
            format_message("invalid flag: {0}", &args),
            "invalid flag: -foo"
        );
        assert_eq!(format_message("{1}{0}{1}", &args), "x-foox");
        assert_eq!(
            format_message("no {placeholder}", &args),
            "no {placeholder}"
        );
        assert_eq!(format_message("tail {", &args), "tail {");
    }
}
