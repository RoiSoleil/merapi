use std::io;
use std::path::Path;

pub struct ArgfileError {
    pub path: String,
    pub error: io::Error,
}

pub fn expand(args: Vec<String>) -> Result<Vec<String>, ArgfileError> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        match arg.strip_prefix('@') {
            Some(rest) if !rest.is_empty() => match rest.strip_prefix('@') {
                Some(_) => out.push(rest.to_string()),
                None => {
                    let text =
                        std::fs::read_to_string(Path::new(rest)).map_err(|error| ArgfileError {
                            path: rest.to_string(),
                            error,
                        })?;
                    out.extend(tokenize(&text));
                }
            },
            _ => out.push(arg),
        }
    }
    Ok(out)
}

pub struct UnmatchedQuote;

pub fn tokenize_env(value: &str) -> Result<Vec<String>, UnmatchedQuote> {
    let mut tokens = Vec::new();
    if value.trim().is_empty() {
        return Ok(tokens);
    }
    let chars: Vec<char> = value.chars().collect();
    let is_space = |c: char| matches!(c, '\x0c' | '\n' | '\r' | '\t' | ' ');
    let mut token = String::new();
    let mut quote: Option<char> = None;
    let mut pos = 0;
    'outer: while pos < chars.len() {
        let c = chars[pos];
        match c {
            '"' | '\'' => {
                match quote {
                    None => quote = Some(c),
                    Some(q) if q == c => quote = None,
                    Some(_) => token.push(c),
                }
                pos += 1;
            }
            c if is_space(c) && quote.is_none() => {
                tokens.push(std::mem::take(&mut token));
                while is_space(chars[pos]) {
                    pos += 1;
                    if pos >= chars.len() {
                        break 'outer;
                    }
                }
            }
            _ => {
                token.push(c);
                pos += 1;
            }
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    match quote {
        Some(_) => Err(UnmatchedQuote),
        None => Ok(tokens),
    }
}

pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while let Some(&c) = chars.peek() {
            match c {
                ' ' | '\t' | '\n' | '\r' | '\x0c' => {
                    chars.next();
                }
                '#' => {
                    while let Some(&c) = chars.peek() {
                        if c == '\n' || c == '\r' {
                            break;
                        }
                        chars.next();
                    }
                }
                _ => break,
            }
        }
        if chars.peek().is_none() {
            return tokens;
        }
        let mut token = String::new();
        let mut quote: Option<char> = None;
        while let Some(c) = chars.next() {
            match c {
                ' ' | '\t' | '\x0c' if quote.is_none() => break,
                '\n' | '\r' => break,
                '\'' | '"' => match quote {
                    None => quote = Some(c),
                    Some(q) if q == c => quote = None,
                    Some(_) => token.push(c),
                },
                '\\' if quote.is_some() => match chars.next() {
                    Some('\n' | '\r') => {
                        while matches!(chars.peek(), Some(' ' | '\n' | '\r' | '\t' | '\x0c')) {
                            chars.next();
                        }
                    }
                    Some('n') => token.push('\n'),
                    Some('r') => token.push('\r'),
                    Some('t') => token.push('\t'),
                    Some('f') => token.push('\x0c'),
                    Some(other) => token.push(other),
                    None => break,
                },
                _ => token.push(c),
            }
        }
        tokens.push(token);
    }
}

#[cfg(test)]
mod tests {
    use super::{tokenize, tokenize_env};

    #[test]
    fn javac_argfile_syntax() {
        let text = "-d out # comment\n-cp 'a b.jar' \"C:\\\\x\\ty\"\n  Foo.java\n";
        assert_eq!(
            tokenize(text),
            vec!["-d", "out", "-cp", "a b.jar", "C:\\x\ty", "Foo.java"]
        );
    }

    #[test]
    fn env_variable_syntax() {
        assert_eq!(
            tokenize_env("-cp \"C:\\tmp\\lib\" #x  -g").ok().unwrap(),
            vec!["-cp", "C:\\tmp\\lib", "#x", "-g"]
        );
        assert!(tokenize_env("\"-g").is_err());
        assert_eq!(
            tokenize_env("-Xmaxerrs \"\" -g").ok().unwrap(),
            vec!["-Xmaxerrs", "", "-g"]
        );
        assert_eq!(tokenize_env(" -g").ok().unwrap(), vec!["", "-g"]);
        assert_eq!(tokenize_env("-g \"\"").ok().unwrap(), vec!["-g"]);
        assert!(tokenize_env("   ").ok().unwrap().is_empty());
    }

    #[test]
    fn continuation_inside_quotes() {
        assert_eq!(tokenize("\"abc\\\n    def\""), vec!["abcdef"]);
    }
}
