use std::sync::OnceLock;

pub const ERROR_SYMBOL: i32 = 137;
pub const MAX_NAME_LENGTH: usize = 41;
pub const NT_OFFSET: i32 = 137;
pub const SCOPE_SIZE: usize = 323;
pub const NUM_RULES: i32 = 936;
pub const NUM_SYMBOLS: usize = 563;
pub const START_STATE: i32 = 991;
pub const EOFT_SYMBOL: i32 = 68;
pub const EOLT_SYMBOL: i32 = 68;
pub const ACCEPT_ACTION: i32 = 17980;
pub const ERROR_ACTION: i32 = 17981;

pub struct Tables {
    lhs: Vec<u16>,
    check: Vec<u16>,
    asb: Vec<u16>,
    pub asr: Vec<u16>,
    nasb: Vec<u16>,
    pub nasr: Vec<u16>,
    pub terminal_index: Vec<u16>,
    pub non_terminal_index: Vec<u16>,
    term_action: Vec<u16>,
    pub scope_prefix: Vec<u16>,
    pub scope_suffix: Vec<u16>,
    pub scope_lhs: Vec<u16>,
    pub scope_state_set: Vec<u16>,
    pub scope_rhs: Vec<u16>,
    pub scope_state: Vec<u16>,
    in_symb: Vec<u16>,
    rhs: &'static [u8],
    term_check: Vec<u16>,
    pub scope_la: Vec<u16>,
    pub name: Vec<String>,
    pub rules_compliance: Vec<i64>,
    pub readable_name: Vec<String>,
    symbols: Vec<i32>,
    templates_index: Vec<u16>,
    templates: Vec<u16>,
    unrepaired: Vec<u16>,
}

fn shorts(bytes: &[u8]) -> Vec<u16> {
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs.iter().map(|b| u16::from_be_bytes(*b)).collect()
}

fn longs(bytes: &[u8]) -> Vec<i64> {
    let (words, _) = bytes.as_chunks::<8>();
    words.iter().map(|b| i64::from_be_bytes(*b)).collect()
}

fn property(line: &str) -> Option<(String, String)> {
    let mut key = String::new();
    let mut chars = line.trim_start().chars();
    if line.starts_with(['#', '!']) {
        return None;
    }
    while let Some(c) = chars.next() {
        match c {
            '\\' => key.extend(chars.next()),
            '=' | ':' => break,
            c => key.push(c),
        }
    }
    let mut value = String::new();
    let mut rest = chars.as_str().trim_start().chars();
    while let Some(c) = rest.next() {
        match c {
            '\\' => value.extend(rest.next()),
            c => value.push(c),
        }
    }
    Some((key, value))
}

pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(load)
}

fn load() -> Tables {
    macro_rules! table {
        ($n:literal) => {
            include_bytes!(concat!("tables/parser", $n, ".rsc")) as &[u8]
        };
    }
    let names = String::from_utf16_lossy(&shorts(table!("20")));
    let mut name = vec![String::new()];
    name.extend(names.split('\n').map(str::to_string));
    let properties: rustc_hash::FxHashMap<String, String> =
        include_str!("tables/readableNames.props")
            .lines()
            .filter_map(property)
            .collect();
    let readable = |(i, n): (usize, &String)| match properties.get(n) {
        Some(text) if i as i32 >= NT_OFFSET && !text.is_empty() => text.clone(),
        _ => n.clone(),
    };
    let terminal_index = shorts(table!("7"));
    let non_terminal_index = shorts(table!("8"));
    let mut symbols = vec![0; name.len()];
    for (symbol, &index) in non_terminal_index.iter().enumerate().rev() {
        symbols[usize::from(index)] = -(symbol as i32);
    }
    for (symbol, &index) in terminal_index.iter().enumerate().rev() {
        symbols[usize::from(index)] = symbol as i32;
    }
    Tables {
        lhs: shorts(table!("1")),
        check: shorts(table!("2")),
        asb: shorts(table!("3")),
        asr: shorts(table!("4")),
        nasb: shorts(table!("5")),
        nasr: shorts(table!("6")),
        terminal_index,
        non_terminal_index,
        term_action: shorts(table!("9")),
        scope_prefix: shorts(table!("10")),
        scope_suffix: shorts(table!("11")),
        scope_lhs: shorts(table!("12")),
        scope_state_set: shorts(table!("13")),
        scope_rhs: shorts(table!("14")),
        scope_state: shorts(table!("15")),
        in_symb: shorts(table!("16")),
        rhs: table!("17"),
        term_check: shorts(table!("18")),
        scope_la: shorts(table!("19")),
        readable_name: name.iter().enumerate().map(readable).collect(),
        name,
        rules_compliance: longs(table!("21")),
        symbols,
        templates_index: shorts(table!("22")),
        templates: shorts(table!("23")),
        unrepaired: shorts(table!("24")),
    }
}

impl Tables {
    fn original_state(&self, state: i32) -> usize {
        let index = (state - (NUM_RULES + 1)) as usize;
        -(i32::from(self.check[index]) - 32768) as usize
    }

    pub fn inserted(&self, name: usize) -> Option<Vec<i32>> {
        let symbol = self.symbols[name];
        if symbol > -1 {
            return Some(vec![symbol]);
        }
        let start = usize::from(self.templates_index[-symbol as usize]);
        let template = self.templates[start..].iter().take_while(|&&t| t != 0);
        (start > 0).then(|| template.map(|&t| i32::from(t)).collect())
    }

    pub fn repairs(&self, completed: usize) -> bool {
        let symbol = self.symbols[completed];
        symbol >= 0 || self.unrepaired[-symbol as usize] == 0
    }

    pub fn asi(&self, state: i32) -> usize {
        usize::from(self.asb[self.original_state(state)])
    }

    pub fn nasi(&self, state: i32) -> usize {
        usize::from(self.nasb[self.original_state(state)])
    }

    pub fn in_symbol(&self, state: i32) -> i32 {
        i32::from(self.in_symb[self.original_state(state)])
    }

    pub fn lhs(&self, rule: i32) -> i32 {
        i32::from(self.lhs[rule as usize])
    }

    pub fn pops(&self, rule: i32) -> i32 {
        i32::from(self.rhs[rule as usize] as i8) - 1
    }

    pub fn nt_action(&self, state: i32, symbol: i32) -> i32 {
        i32::from(self.lhs[(state + symbol) as usize])
    }

    pub fn t_action(&self, state: i32, symbol: i32) -> i32 {
        let base = i32::from(self.lhs[state as usize]);
        let at = (base + symbol) as usize;
        let index = match self.term_check.get(at) {
            Some(&found) if i32::from(found) == symbol => at,
            _ => base as usize,
        };
        i32::from(self.term_action[index])
    }

    pub fn terminal_name(&self, symbol: i32) -> &str {
        &self.name[usize::from(self.terminal_index[symbol as usize])]
    }

    pub fn rule(&self, rule: i32) -> &str {
        let symbol = self.lhs(rule) as usize;
        &self.name[usize::from(self.non_terminal_index[symbol])]
    }
}
