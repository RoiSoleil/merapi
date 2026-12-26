use super::lex::LexStream;
use super::scan::Source;
use super::tables::{
    ACCEPT_ACTION, EOFT_SYMBOL, EOLT_SYMBOL, ERROR_ACTION, ERROR_SYMBOL, MAX_NAME_LENGTH,
    NT_OFFSET, NUM_RULES, NUM_SYMBOLS, SCOPE_SIZE, START_STATE, Tables,
};
use super::token::Token;
use super::{Problem, report};

const STACK_INCREMENT: usize = 256;
const BUFF_UBOUND: usize = 31;
const BUFF_SIZE: usize = 32;
const MAX_DISTANCE: i32 = 30;
const MIN_DISTANCE: i32 = 3;
const NIL: i32 = -1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Code {
    Unset,
    Before,
    Insertion,
    Invalid,
    Substitution,
    Deletion,
    Merge,
    Misplaced,
    Scope,
    Secondary,
    Eof,
}

#[derive(Clone, Copy, Default)]
struct Candidate {
    symbol: i32,
    location: i32,
}

#[derive(Clone, Copy)]
struct Primary {
    distance: i32,
    misspell: i32,
    code: Code,
    position: usize,
    symbol: i32,
}

impl Primary {
    fn at(position: usize, distance: i32) -> Primary {
        Primary {
            distance,
            misspell: 0,
            code: Code::Unset,
            position,
            symbol: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Secondary {
    code: Code,
    distance: i32,
    position: usize,
    stack_position: i32,
    deletions: i32,
    symbol: i32,
    on_next: bool,
}

impl Secondary {
    fn new() -> Secondary {
        Secondary {
            code: Code::Unset,
            distance: 0,
            position: 0,
            stack_position: 0,
            deletions: 0,
            symbol: 0,
            on_next: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Stack,
    Previous,
    Next,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub start: u32,
    pub end: u32,
    pub over: bool,
    pub tokens: Vec<Token>,
}

pub struct Repair<'n> {
    pub code: Code,
    pub name: &'n str,
    pub inserted: String,
    pub completed: Option<&'n str>,
    pub token: Option<(Token, &'n str)>,
    pub start: u32,
    pub end: u32,
}

pub struct DiagnoseParser<'s> {
    tables: &'static Tables,
    src: &'s Source<'s>,
    lex: LexStream<'s>,
    level: i64,
    max: usize,
    problems: Vec<Problem>,
    edits: Vec<Edit>,
    error_token: i32,
    error_start: u32,
    current: i32,
    length: usize,
    top: i32,
    stack: Vec<i32>,
    location: Vec<i32>,
    location_start: Vec<u32>,
    temp_top: i32,
    temp: Vec<i32>,
    previous_top: i32,
    previous: Vec<i32>,
    next_top: i32,
    next: Vec<i32>,
    scope_top: usize,
    scope_index: Vec<usize>,
    scope_position: Vec<i32>,
    list: Vec<i32>,
    buffer: [i32; BUFF_SIZE],
    seen: Vec<i32>,
    pool: Vec<(i32, i32)>,
    end_name: &'static str,
}

fn misspelled(name: &str, token: &str) -> i32 {
    let lower = |text: &str| -> Vec<u32> {
        let mut all: Vec<u32> = text
            .chars()
            .map(|c| u32::from(c.to_ascii_lowercase()))
            .collect();
        all.push(0);
        all
    };
    let s1 = lower(name);
    let length = token.chars().count();
    let cut: String = token.chars().take(MAX_NAME_LENGTH).collect();
    let s2 = lower(&cut);
    let (n, m) = (s1.len() - 1, s2.len() - 1);
    if n == 1 && m == 1 {
        let pair = (
            char::from_u32(s1[0]).unwrap_or(' '),
            char::from_u32(s2[0]).unwrap_or(' '),
        );
        if matches!(
            pair,
            (';', ',')
                | (',', ';')
                | (';', ':')
                | (':', ';')
                | ('.', ',')
                | (',', '.')
                | ('\'', '"')
                | ('"', '\'')
        ) {
            return 3;
        }
    }
    let (mut count, mut prefix, mut errors) = (0, 0, 0);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if s1[i] == s2[j] {
            count += 1;
            i += 1;
            j += 1;
            if errors == 0 {
                prefix += 1;
            }
        } else if s1[i + 1] == s2[j] && s1[i] == s2[j + 1] {
            count += 2;
            i += 2;
            j += 2;
            errors += 1;
        } else if s1[i + 1] == s2[j + 1] {
            i += 1;
            j += 1;
            errors += 1;
        } else {
            if n - i > m - j {
                i += 1;
            } else if m - j > n - i {
                j += 1;
            } else {
                i += 1;
                j += 1;
            }
            errors += 1;
        }
    }
    if i < n || j < m {
        errors += 1;
    }
    if errors > n.min(m) / 6 + 1 {
        count = prefix;
    }
    (count * 10 / (n.max(length) + errors)) as i32
}

impl<'s> DiagnoseParser<'s> {
    pub fn new(
        src: &'s Source<'s>,
        lex: LexStream<'s>,
        max: usize,
        end_name: &'static str,
    ) -> DiagnoseParser<'s> {
        DiagnoseParser {
            tables: src.tables,
            src,
            lex,
            level: i64::from(src.options.source + 44) << 16,
            max,
            problems: Vec::new(),
            edits: Vec::new(),
            error_token: 0,
            error_start: 0,
            current: 0,
            length: 0,
            top: 0,
            stack: Vec::new(),
            location: Vec::new(),
            location_start: Vec::new(),
            temp_top: 0,
            temp: Vec::new(),
            previous_top: -1,
            previous: Vec::new(),
            next_top: -1,
            next: Vec::new(),
            scope_top: 0,
            scope_index: Vec::new(),
            scope_position: Vec::new(),
            list: vec![0; NUM_SYMBOLS + 1],
            buffer: [0; BUFF_SIZE],
            seen: Vec::new(),
            pool: Vec::new(),
            end_name,
        }
    }

    fn grow(&mut self) {
        self.length += STACK_INCREMENT;
        for stack in [
            &mut self.stack,
            &mut self.location,
            &mut self.temp,
            &mut self.previous,
            &mut self.next,
            &mut self.scope_position,
        ] {
            stack.resize(self.length, 0);
        }
        self.location_start.resize(self.length, 0);
        self.scope_index.resize(self.length, 0);
    }

    fn state(&self, which: Which, index: i32) -> i32 {
        let index = index as usize;
        match which {
            Which::Stack => self.stack[index],
            Which::Previous => self.previous[index],
            Which::Next => self.next[index],
        }
    }

    fn state_mut(&mut self, which: Which, index: i32) -> &mut i32 {
        let index = index as usize;
        match which {
            Which::Stack => &mut self.stack[index],
            Which::Previous => &mut self.previous[index],
            Which::Next => &mut self.next[index],
        }
    }

    fn above(&self, which: Which, highest: i32) -> i32 {
        match self.temp_top > highest {
            true => self.temp[self.temp_top as usize],
            false => self.state(which, self.temp_top),
        }
    }

    pub fn run(mut self) -> (Vec<Problem>, Vec<Edit>) {
        self.diagnose();
        (self.problems, self.edits)
    }

    fn diagnose(&mut self) {
        let tables = self.tables;
        self.lex.rewind();
        self.current = self.lex.get();
        let mut act = START_STATE;
        self.grow();
        self.top = 0;
        self.stack[0] = act;
        let mut token = self.lex.kind(self.current);
        self.location[0] = self.current;
        self.location_start[0] = self.lex.start(self.current);
        loop {
            let mut previous_pos = -1;
            self.previous_top = -1;
            let mut next_pos = -1;
            self.next_top = -1;
            let mut pos = self.top;
            self.temp_top = self.top - 1;
            let all = self.top as usize + 1;
            self.src.tick(all as u64);
            self.temp[..all].copy_from_slice(&self.stack[..all]);
            act = tables.t_action(act, token);
            while act <= NUM_RULES {
                loop {
                    self.temp_top -= tables.pops(act);
                    act = tables.nt_action(self.temp[self.temp_top as usize], tables.lhs(act));
                    if act > NUM_RULES {
                        break;
                    }
                }
                if self.temp_top as usize + 1 >= self.length {
                    self.grow();
                }
                pos = pos.min(self.temp_top);
                self.temp[self.temp_top as usize + 1] = act;
                act = tables.t_action(act, token);
            }
            while !(ACCEPT_ACTION..=ERROR_ACTION).contains(&act) {
                self.src.tick(1);
                self.next_top = self.temp_top + 1;
                for i in next_pos + 1..=self.next_top {
                    self.next[i as usize] = self.temp[i as usize];
                }
                for i in pos + 1..=self.next_top {
                    self.location[i as usize] = self.location[self.top as usize];
                    self.location_start[i as usize] = self.location_start[self.top as usize];
                }
                if act > ERROR_ACTION {
                    act -= ERROR_ACTION;
                    loop {
                        self.next_top -= tables.pops(act);
                        act = tables.nt_action(self.next[self.next_top as usize], tables.lhs(act));
                        if act > NUM_RULES {
                            break;
                        }
                    }
                    pos = pos.min(self.next_top);
                }
                if self.next_top as usize + 1 >= self.length {
                    self.grow();
                }
                self.temp_top = self.next_top;
                self.next_top += 1;
                self.next[self.next_top as usize] = act;
                next_pos = self.next_top;
                self.current = self.lex.get();
                token = self.lex.kind(self.current);
                act = tables.t_action(act, token);
                while act <= NUM_RULES {
                    loop {
                        let symbol = tables.lhs(act);
                        self.temp_top -= tables.pops(act);
                        act = match self.temp_top > next_pos {
                            true => self.temp[self.temp_top as usize],
                            false => self.next[self.temp_top as usize],
                        };
                        act = tables.nt_action(act, symbol);
                        if act > NUM_RULES {
                            break;
                        }
                    }
                    if self.temp_top as usize + 1 >= self.length {
                        self.grow();
                    }
                    next_pos = next_pos.min(self.temp_top);
                    self.temp[self.temp_top as usize + 1] = act;
                    act = tables.t_action(act, token);
                }
                if act != ERROR_ACTION {
                    self.previous_top = self.top;
                    for i in previous_pos + 1..=self.previous_top {
                        self.previous[i as usize] = self.stack[i as usize];
                    }
                    previous_pos = pos;
                    self.top = self.next_top;
                    for i in pos + 1..=self.top {
                        self.stack[i as usize] = self.next[i as usize];
                    }
                    self.location[self.top as usize] = self.current;
                    self.location_start[self.top as usize] = self.lex.start(self.current);
                    pos = next_pos;
                }
            }
            if act == ERROR_ACTION {
                let candidate = self.recover(self.current);
                if self.problems.len() > self.max || self.src.exhausted() {
                    return;
                }
                act = self.stack[self.top as usize];
                if candidate.symbol == 0 {
                    break;
                } else if candidate.symbol > NT_OFFSET {
                    act = tables.nt_action(act, candidate.symbol - NT_OFFSET);
                    while act <= NUM_RULES {
                        self.top -= tables.pops(act);
                        act = tables.nt_action(self.stack[self.top as usize], tables.lhs(act));
                    }
                    self.top += 1;
                    if self.top as usize + 1 >= self.length {
                        self.grow();
                    }
                    self.stack[self.top as usize] = act;
                    self.current = self.lex.get();
                    token = self.lex.kind(self.current);
                    self.location[self.top as usize] = self.current;
                    self.location_start[self.top as usize] = self.lex.start(self.current);
                } else {
                    token = candidate.symbol;
                    self.location[self.top as usize] = candidate.location;
                    self.location_start[self.top as usize] = self.lex.start(candidate.location);
                }
            }
            if act == ACCEPT_ACTION {
                break;
            }
        }
    }

    fn recover(&mut self, error_token: i32) -> Candidate {
        self.error_token = error_token;
        self.error_start = self.lex.start(error_token);
        let before = self.lex.previous(error_token);
        let candidate = self.primary_phase(error_token);
        if candidate.symbol != 0 {
            return candidate;
        }
        let candidate = self.secondary_phase(error_token);
        if candidate.symbol != 0 {
            return candidate;
        }
        if self.lex.at_end(error_token) {
            let name = self.terminal(EOFT_SYMBOL);
            self.report(Code::Eof, name, before, before, 0);
            return Candidate {
                symbol: 0,
                location: error_token,
            };
        }
        while !self.lex.at_end(self.buffer[BUFF_UBOUND]) && !self.src.exhausted() {
            let from = self.buffer[(MAX_DISTANCE - MIN_DISTANCE + 2) as usize];
            let candidate = self.secondary_phase(from);
            if candidate.symbol != 0 {
                return candidate;
            }
        }
        let mut i = BUFF_UBOUND;
        while i > 0 && self.lex.at_end(self.buffer[i]) {
            i -= 1;
        }
        let kind = self.lex.kind(before);
        let name = self.terminal(kind);
        self.report(Code::Deletion, name, error_token, self.buffer[i], 0);
        Candidate {
            symbol: 0,
            location: self.buffer[i],
        }
    }

    fn terminal(&self, symbol: i32) -> i32 {
        i32::from(self.tables.terminal_index[symbol as usize])
    }

    fn non_terminal(&self, symbol: i32) -> i32 {
        i32::from(self.tables.non_terminal_index[symbol as usize])
    }

    fn primary_phase(&mut self, error_token: i32) -> Candidate {
        let i = if self.next_top >= 0 { 3 } else { 2 };
        self.buffer[i] = error_token;
        for j in (1..=i).rev() {
            self.buffer[j - 1] = self.lex.previous(self.buffer[j]);
        }
        for k in i + 1..BUFF_SIZE {
            self.buffer[k] = self.lex.next(self.buffer[k - 1]);
        }
        let mut repair = Primary::at(0, 0);
        if self.next_top >= 0 {
            repair.position = 3;
            repair = self.check_primary(Which::Next, self.next_top, repair);
        }
        let better = |new: &Primary, old: &Primary| {
            new.distance > old.distance || new.misspell > old.misspell
        };
        let mut new = repair;
        new.position = 2;
        new = self.check_primary(Which::Stack, self.top, new);
        if better(&new, &repair) {
            repair = new;
        }
        if self.previous_top >= 0 {
            let mut new = repair;
            new.position = 1;
            new = self.check_primary(Which::Previous, self.previous_top, new);
            if better(&new, &repair) {
                repair = new;
            }
        }
        let secondary = match self.next_top >= 0 {
            true => self.secondary_check(Which::Next, self.next_top, 3, repair.distance),
            false => self.secondary_check(Which::Stack, self.top, 2, repair.distance),
        };
        if secondary {
            return Candidate::default();
        }
        repair.distance = repair.distance - repair.position as i32 + 1;
        if matches!(
            repair.code,
            Code::Invalid | Code::Deletion | Code::Substitution | Code::Merge
        ) {
            repair.distance -= 1;
        }
        if repair.distance < MIN_DISTANCE {
            return Candidate::default();
        }
        if repair.code == Code::Insertion && self.buffer[repair.position - 1] == 0 {
            repair.code = Code::Before;
        }
        if repair.position == 1 {
            self.top = self.previous_top;
            let all = self.top as usize + 1;
            self.stack[..all].copy_from_slice(&self.previous[..all]);
        } else if self.next_top >= 0 && repair.position >= 3 {
            self.top = self.next_top;
            let all = self.top as usize + 1;
            self.stack[..all].copy_from_slice(&self.next[..all]);
            self.location[self.top as usize] = self.buffer[3];
            self.location_start[self.top as usize] = self.lex.start(self.buffer[3]);
        }
        self.primary_diagnosis(repair)
    }

    fn merge_candidate(&mut self, state: i32, position: usize) -> i32 {
        let first = self.lex.name(self.buffer[position]);
        let second = self.lex.name(self.buffer[position + 1]);
        let merged = format!("{first}{second}");
        let tables = self.tables;
        let asr = tables.asr[tables.asi(state)..].iter();
        let mut symbols = asr.map(|&s| i32::from(s)).take_while(|&s| s != 0);
        symbols
            .find(|&s| merged.eq_ignore_ascii_case(tables.terminal_name(s)))
            .unwrap_or(0)
    }

    fn check_primary(&mut self, which: Which, stack_top: i32, mut repair: Primary) -> Primary {
        let tables = self.tables;
        let position = repair.position;
        let scope = self.scope_trial(which, stack_top, repair);
        if scope.distance > repair.distance {
            repair = scope;
        }
        if self.buffer[position] != 0 && self.buffer[position + 1] != 0 {
            let symbol = self.merge_candidate(self.state(which, stack_top), position);
            if symbol != 0 {
                let j = self.parse_check(which, stack_top, symbol, position + 2);
                if j > repair.distance || j == repair.distance && repair.misspell < 10 {
                    repair.misspell = 10;
                    repair.symbol = symbol;
                    repair.distance = j;
                    repair.code = Code::Merge;
                }
            }
        }
        let following = self.lex.kind(self.buffer[position + 1]);
        let j = self.parse_check(which, stack_top, following, position + 2);
        let k = match self.lex.kind(self.buffer[position]) == EOLT_SYMBOL
            && self.lex.after_eol(self.buffer[position + 1])
        {
            true => 10,
            false => 0,
        };
        if j > repair.distance || j == repair.distance && k > repair.misspell {
            repair.misspell = k;
            repair.code = Code::Deletion;
            repair.distance = j;
        }
        let bottom = self.state(which, stack_top);
        let mut next_state = bottom;
        let mut max_pos = stack_top;
        self.temp_top = stack_top - 1;
        let token = self.lex.kind(self.buffer[position]);
        self.lex.reset(self.buffer[position + 1]);
        let mut act = tables.t_action(next_state, token);
        while act <= NUM_RULES {
            loop {
                self.temp_top -= tables.pops(act);
                let symbol = tables.lhs(act);
                act = tables.nt_action(self.above(which, max_pos), symbol);
                if act > NUM_RULES {
                    break;
                }
            }
            max_pos = max_pos.min(self.temp_top);
            self.temp[self.temp_top as usize + 1] = act;
            next_state = act;
            act = tables.t_action(next_state, token);
        }
        let mut root = 0i32;
        let link = |list: &mut Vec<i32>, root: &mut i32, symbol: i32| {
            if *root == 0 {
                list[symbol as usize] = symbol;
            } else {
                list[symbol as usize] = list[*root as usize];
                list[*root as usize] = symbol;
            }
            *root = symbol;
        };
        let usable = |s: i32| s != EOFT_SYMBOL && s != ERROR_SYMBOL;
        for &symbol in tables.asr[tables.asi(next_state)..]
            .iter()
            .take_while(|&&s| s != 0)
        {
            let symbol = i32::from(symbol);
            if usable(symbol) {
                link(&mut self.list, &mut root, symbol);
            }
        }
        if bottom != next_state {
            for &symbol in tables.asr[tables.asi(bottom)..]
                .iter()
                .take_while(|&&s| s != 0)
            {
                let symbol = i32::from(symbol);
                if usable(symbol) && self.list[symbol as usize] == 0 {
                    link(&mut self.list, &mut root, symbol);
                }
            }
        }
        let first = std::mem::take(&mut self.list[root as usize]);
        root = first;
        let mut symbol = root;
        while symbol != 0 {
            let k = match symbol == EOLT_SYMBOL && self.lex.after_eol(self.buffer[position]) {
                true => 10,
                false => 0,
            };
            let j = self.parse_check(which, stack_top, symbol, position);
            if j > repair.distance || j == repair.distance && k > repair.misspell {
                repair.misspell = k;
                repair.distance = j;
                repair.symbol = symbol;
                repair.code = Code::Insertion;
            }
            symbol = self.list[symbol as usize];
        }
        symbol = root;
        if self.buffer[position] != 0 {
            while symbol != 0 {
                let k = match symbol == EOLT_SYMBOL && self.lex.after_eol(self.buffer[position + 1])
                {
                    true => 10,
                    false => {
                        let name = self.lex.name(self.buffer[position]);
                        misspelled(tables.terminal_name(symbol), name)
                    }
                };
                let j = self.parse_check(which, stack_top, symbol, position + 1);
                if j > repair.distance || j == repair.distance && k > repair.misspell {
                    repair.misspell = k;
                    repair.distance = j;
                    repair.symbol = symbol;
                    repair.code = Code::Substitution;
                }
                symbol = std::mem::take(&mut self.list[symbol as usize]);
            }
        }
        for &symbol in tables.nasr[tables.nasi(bottom)..]
            .iter()
            .take_while(|&&s| s != 0)
        {
            let symbol = i32::from(symbol) + NT_OFFSET;
            let j = self.parse_check(which, stack_top, symbol, position + 1);
            if j > repair.distance {
                repair.misspell = 0;
                repair.distance = j;
                repair.symbol = symbol;
                repair.code = Code::Invalid;
            }
            let j = self.parse_check(which, stack_top, symbol, position);
            if j > repair.distance || j == repair.distance && repair.code == Code::Invalid {
                repair.misspell = 0;
                repair.distance = j;
                repair.symbol = symbol;
                repair.code = Code::Insertion;
            }
        }
        repair
    }

    fn primary_diagnosis(&mut self, mut repair: Primary) -> Candidate {
        let position = repair.position;
        let before = self.buffer[position - 1];
        let current = self.buffer[position];
        let bottom = self.stack[self.top as usize];
        match repair.code {
            Code::Insertion | Code::Before => {
                let name = match repair.symbol > NT_OFFSET {
                    true => self.non_terminal_name(bottom, repair.symbol, position),
                    false => self.terminal_index(repair.symbol, position),
                };
                let at = match repair.code {
                    Code::Insertion => before,
                    _ => current,
                };
                self.report(repair.code, name, at, at, 0);
            }
            Code::Invalid => {
                let name = self.non_terminal_name(bottom, repair.symbol, position + 1);
                self.report(repair.code, name, current, current, 0);
            }
            Code::Substitution => {
                let own = self.terminal(repair.symbol);
                let mut name = own;
                if repair.misspell < 6 {
                    name = self.terminal_index(repair.symbol, position + 1);
                    if name != own {
                        repair.code = Code::Invalid;
                    }
                }
                self.report(repair.code, name, current, current, 0);
            }
            Code::Merge => {
                let name = self.terminal(repair.symbol);
                let last = self.lex.next(current);
                self.report(repair.code, name, current, last, 0);
            }
            Code::Scope => {
                repair.symbol = self.report_scopes(before, position);
            }
            _ => {
                let name = self.terminal(ERROR_SYMBOL);
                self.report(repair.code, name, current, current, 0);
            }
        }
        match repair.code {
            Code::Insertion | Code::Before | Code::Scope => {
                self.lex.reset(self.buffer[position]);
                Candidate {
                    symbol: repair.symbol,
                    location: self.buffer[position],
                }
            }
            Code::Invalid | Code::Substitution => {
                self.lex.reset(self.buffer[position + 1]);
                Candidate {
                    symbol: repair.symbol,
                    location: self.buffer[position],
                }
            }
            Code::Merge => {
                self.lex.reset(self.buffer[position + 2]);
                Candidate {
                    symbol: repair.symbol,
                    location: self.buffer[position],
                }
            }
            _ => {
                let candidate = Candidate {
                    location: self.buffer[position + 1],
                    symbol: self.lex.kind(self.buffer[position + 1]),
                };
                self.lex.reset(self.buffer[position + 2]);
                candidate
            }
        }
    }

    fn report_scopes(&mut self, last: i32, position: usize) -> i32 {
        let tables = self.tables;
        for i in 0..self.scope_top {
            let index = self.scope_index[i];
            let location = self.location[self.scope_position[i] as usize];
            let completed = self.non_terminal(i32::from(tables.scope_lhs[index]));
            self.report(Code::Scope, -(index as i32), location, last, completed);
        }
        let index = self.scope_index[self.scope_top];
        let symbol = i32::from(tables.scope_lhs[index]) + NT_OFFSET;
        self.top = self.scope_position[self.scope_top];
        let location = self.location[self.top as usize];
        let completed = self.non_terminal_name(self.stack[self.top as usize], symbol, position);
        self.report(Code::Scope, -(index as i32), location, last, completed);
        symbol
    }

    fn terminal_index(&mut self, symbol: i32, position: usize) -> i32 {
        let tables = self.tables;
        let stack_top = self.top;
        let mut max_pos = stack_top;
        let mut highest = symbol;
        self.temp_top = stack_top - 1;
        self.lex.reset(self.buffer[position]);
        let mut act = tables.t_action(self.stack[stack_top as usize], symbol);
        while act <= NUM_RULES {
            loop {
                self.temp_top -= tables.pops(act);
                let lhs = tables.lhs(act);
                act = tables.nt_action(self.above(Which::Stack, max_pos), lhs);
                if act > NUM_RULES {
                    break;
                }
            }
            max_pos = max_pos.min(self.temp_top);
            self.temp[self.temp_top as usize + 1] = act;
            act = tables.t_action(act, symbol);
        }
        self.temp_top += 1;
        let threshold = self.temp_top;
        let token = self.lex.kind(self.buffer[position]);
        self.lex.reset(self.buffer[position + 1]);
        if act > ERROR_ACTION {
            act -= ERROR_ACTION;
        } else {
            self.temp[self.temp_top as usize + 1] = act;
            act = tables.t_action(act, token);
        }
        let name = |this: &DiagnoseParser, highest: i32| match highest > NT_OFFSET {
            true => this.non_terminal(highest - NT_OFFSET),
            false => this.terminal(highest),
        };
        while act <= NUM_RULES {
            loop {
                self.temp_top -= tables.pops(act);
                if self.temp_top < threshold {
                    return name(self, highest);
                }
                let lhs = tables.lhs(act);
                if self.temp_top == threshold {
                    highest = lhs + NT_OFFSET;
                }
                act = tables.nt_action(self.above(Which::Stack, max_pos), lhs);
                if act > NUM_RULES {
                    break;
                }
            }
            if self.temp_top as usize + 1 >= self.length {
                self.grow();
            }
            self.temp[self.temp_top as usize + 1] = act;
            act = tables.t_action(act, token);
        }
        name(self, highest)
    }

    fn non_terminal_name(&mut self, start: i32, symbol: i32, position: usize) -> i32 {
        let tables = self.tables;
        let mut highest = symbol - NT_OFFSET;
        let token = self.lex.kind(self.buffer[position]);
        self.lex.reset(self.buffer[position + 1]);
        self.temp_top = 0;
        self.temp[0] = start;
        let mut act = tables.nt_action(start, highest);
        if act > NUM_RULES {
            self.temp[1] = act;
            act = tables.t_action(act, token);
        }
        while act <= NUM_RULES {
            loop {
                self.temp_top -= tables.pops(act);
                if self.temp_top < 0 {
                    return self.non_terminal(highest);
                }
                if self.temp_top == 0 {
                    highest = tables.lhs(act);
                }
                act = tables.nt_action(self.temp[self.temp_top as usize], tables.lhs(act));
                if act > NUM_RULES {
                    break;
                }
            }
            self.temp[self.temp_top as usize + 1] = act;
            act = tables.t_action(act, token);
        }
        self.non_terminal(highest)
    }

    fn scope_trial(&mut self, which: Which, stack_top: i32, mut repair: Primary) -> Primary {
        self.seen.clear();
        self.seen.resize(stack_top.max(0) as usize + 2, NIL);
        self.src.tick(stack_top.max(0) as u64 / 16);
        self.pool.clear();
        self.scope_check(which, stack_top, &mut repair, 0);
        repair.code = Code::Scope;
        repair.misspell = 10;
        repair
    }

    fn scope_check(&mut self, which: Which, stack_top: i32, repair: &mut Primary, depth: usize) {
        if depth > 20 || self.src.exhausted() {
            return;
        }
        let tables = self.tables;
        if self.seen.len() <= stack_top as usize {
            self.seen.resize(stack_top as usize + 1, NIL);
        }
        let bottom = self.state(which, stack_top);
        let mut i = self.seen[stack_top as usize];
        while i != NIL {
            let (state, next) = self.pool[i as usize];
            if state == bottom {
                return;
            }
            i = next;
        }
        self.pool.push((bottom, self.seen[stack_top as usize]));
        self.seen[stack_top as usize] = self.pool.len() as i32 - 1;
        'next: for i in 0..SCOPE_SIZE {
            self.src.tick(1);
            self.temp_top = stack_top - 1;
            let mut max_pos = stack_top;
            let token = i32::from(tables.scope_la[i]);
            self.lex.reset(self.buffer[repair.position]);
            let mut act = tables.t_action(self.state(which, stack_top), token);
            while act <= NUM_RULES {
                loop {
                    self.temp_top -= tables.pops(act);
                    let lhs = tables.lhs(act);
                    act = tables.nt_action(self.above(which, max_pos), lhs);
                    if act > NUM_RULES {
                        break;
                    }
                }
                if self.temp_top as usize + 1 >= self.length {
                    return;
                }
                max_pos = max_pos.min(self.temp_top);
                self.temp[self.temp_top as usize + 1] = act;
                act = tables.t_action(act, token);
            }
            if act == ERROR_ACTION {
                continue;
            }
            let mut k = usize::from(tables.scope_prefix[i]);
            let mut j = self.temp_top + 1;
            while j > max_pos
                && tables.in_symbol(self.temp[j as usize]) == i32::from(tables.scope_rhs[k])
            {
                k += 1;
                j -= 1;
            }
            if j == max_pos {
                while j >= 1
                    && tables.in_symbol(self.state(which, j)) == i32::from(tables.scope_rhs[k])
                {
                    k += 1;
                    j -= 1;
                }
            }
            let marked = match max_pos < stack_top {
                true => max_pos + 1,
                false => stack_top,
            };
            if tables.scope_rhs[k] != 0 || j >= marked {
                continue;
            }
            let position = j;
            let wanted = self.state(which, position);
            let set = usize::from(tables.scope_state_set[i]);
            let mut states = tables.scope_state[set..].iter().take_while(|&&s| s != 0);
            if !states.any(|&s| i32::from(s) == wanted) {
                continue;
            }
            let before = repair.distance;
            let lhs = i32::from(tables.scope_lhs[i]);
            let distance = self.parse_check(which, position, lhs + NT_OFFSET, repair.position);
            if distance - repair.position as i32 + 1 < MIN_DISTANCE {
                let mut top = position;
                let mut act = tables.nt_action(self.state(which, top), lhs);
                while act <= NUM_RULES {
                    if tables.rules_compliance[act as usize] > self.level {
                        continue 'next;
                    }
                    top -= tables.pops(act);
                    act = tables.nt_action(self.state(which, top), tables.lhs(act));
                }
                top += 1;
                let saved = std::mem::replace(self.state_mut(which, top), act);
                self.scope_check(which, top, repair, depth + 1);
                *self.state_mut(which, top) = saved;
            } else if distance > repair.distance {
                self.scope_top = depth;
                repair.distance = distance;
            }
            if self.lex.at_end(self.buffer[repair.position]) && repair.distance == before {
                self.scope_top = depth;
                repair.distance = MAX_DISTANCE;
            }
            if repair.distance > before {
                self.scope_index[depth] = i;
                self.scope_position[depth] = position;
                return;
            }
        }
    }

    fn secondary_check(
        &mut self,
        which: Which,
        stack_top: i32,
        position: usize,
        distance: i32,
    ) -> bool {
        let token = self.lex.kind(self.buffer[position]);
        for top in (0..stack_top).rev() {
            let j = self.parse_check(which, top, token, position + 1);
            if j - position as i32 + 1 > MIN_DISTANCE && j > distance {
                return true;
            }
        }
        let repair = self.scope_trial(which, stack_top, Primary::at(position + 1, distance));
        repair.distance - position as i32 > MIN_DISTANCE && repair.distance > distance
    }

    fn fill(&mut self, from: usize, token: i32) {
        self.buffer[from] = token;
        for k in (0..from).rev() {
            self.buffer[k] = self.lex.previous(self.buffer[k + 1]);
        }
        let last = if from == 2 { BUFF_UBOUND } else { BUFF_SIZE };
        for k in from + 1..last {
            self.buffer[k] = self.lex.next(self.buffer[k - 1]);
        }
        if from == 2 {
            self.buffer[BUFF_UBOUND] = 0;
        }
    }

    fn last_useful(&mut self) -> i32 {
        let mut last = MAX_DISTANCE - 1;
        while last >= 1 && self.lex.at_end(self.buffer[last as usize]) {
            last -= 1;
        }
        last + 1
    }

    fn secondary_phase(&mut self, error_token: i32) -> Candidate {
        let mut repair = Secondary::new();
        let mut misplaced = Secondary::new();
        let mut next_last = 0;
        if self.next_top >= 0 {
            self.fill(2, error_token);
            next_last = self.last_useful();
            let top = self.next_top as usize;
            let saved = (self.location[top], self.location_start[top]);
            self.location[top] = self.buffer[2];
            self.location_start[top] = self.lex.start(self.buffer[2]);
            misplaced.deletions = self.next_top;
            self.misplacement(Which::Next, self.next_top, next_last, &mut misplaced);
            if misplaced.on_next {
                misplaced.distance += 1;
            }
            repair.deletions = self.next_top + BUFF_UBOUND as i32;
            self.secondary_recovery(Which::Next, self.next_top, next_last, &mut repair);
            if repair.on_next {
                repair.distance += 1;
            }
            (self.location[top], self.location_start[top]) = saved;
        } else {
            misplaced.deletions = self.top;
            repair.deletions = self.top + BUFF_UBOUND as i32;
        }
        self.fill(3, error_token);
        let mut last_index = self.last_useful();
        self.misplacement(Which::Stack, self.top, last_index, &mut misplaced);
        self.secondary_recovery(Which::Stack, self.top, last_index, &mut repair);
        if misplaced.distance > MIN_DISTANCE
            && (misplaced.deletions <= repair.deletions
                || misplaced.distance - misplaced.deletions >= repair.distance - repair.deletions)
        {
            repair.code = Code::Misplaced;
            repair.stack_position = misplaced.stack_position;
            repair.position = 2;
            repair.deletions = misplaced.deletions;
            repair.distance = misplaced.distance;
            repair.on_next = misplaced.on_next;
        }
        if repair.on_next {
            self.top = self.next_top;
            let all = self.top as usize + 1;
            self.stack[..all].copy_from_slice(&self.next[..all]);
            self.fill(2, error_token);
            self.location[self.next_top as usize] = self.buffer[2];
            self.location_start[self.next_top as usize] = self.lex.start(self.buffer[2]);
            last_index = next_last;
        }
        if matches!(repair.code, Code::Secondary | Code::Deletion) {
            let mut scope = Primary::at(2, 0);
            while scope.position <= repair.position && repair.code != Code::Scope {
                scope = self.scope_trial(Which::Stack, self.top, scope);
                let j = match scope.distance == MAX_DISTANCE {
                    true => last_index,
                    false => scope.distance,
                };
                let k = scope.position as i32 - 1;
                if j - k > MIN_DISTANCE && j - k > repair.distance - repair.deletions {
                    repair.code = Code::Scope;
                    let index = self.scope_index[self.scope_top];
                    repair.symbol = i32::from(self.tables.scope_lhs[index]) + NT_OFFSET;
                    repair.stack_position = self.top;
                    repair.position = scope.position;
                }
                scope.position += 1;
            }
        }
        if repair.code == Code::Unset && self.lex.at_end(self.buffer[last_index as usize]) {
            let mut scope = Primary::at(last_index as usize, 0);
            let mut top = self.top;
            while top >= 0 && repair.code == Code::Unset && !self.src.exhausted() {
                scope = self.scope_trial(Which::Stack, top, scope);
                if scope.distance > 0 {
                    repair.code = Code::Scope;
                    let index = self.scope_index[self.scope_top];
                    repair.symbol = i32::from(self.tables.scope_lhs[index]) + NT_OFFSET;
                    repair.stack_position = top;
                    repair.position = scope.position;
                }
                top -= 1;
            }
        }
        if repair.code == Code::Unset {
            return Candidate::default();
        }
        self.secondary_diagnosis(&mut repair);
        match repair.code {
            Code::Misplaced | Code::Deletion => {
                let at = match repair.code {
                    Code::Misplaced => self.buffer[2],
                    _ => self.buffer[repair.position],
                };
                let candidate = Candidate {
                    location: at,
                    symbol: self.lex.kind(at),
                };
                let next = self.lex.next(at);
                self.lex.reset(next);
                candidate
            }
            _ => {
                self.lex.reset(self.buffer[repair.position]);
                Candidate {
                    symbol: repair.symbol,
                    location: self.buffer[repair.position],
                }
            }
        }
    }

    fn misplacement(
        &mut self,
        which: Which,
        stack_top: i32,
        last_index: i32,
        repair: &mut Secondary,
    ) {
        let mut previous = self.buffer[2];
        let mut deletions = 0;
        let token = self.lex.kind(self.buffer[2]);
        for top in (0..stack_top).rev() {
            if self.location[top as usize] < previous {
                deletions += 1;
            }
            previous = self.location[top as usize];
            let mut j = self.parse_check(which, top, token, 3);
            if j == MAX_DISTANCE {
                j = last_index;
            }
            if j > MIN_DISTANCE && j - deletions > repair.distance - repair.deletions {
                repair.stack_position = top;
                repair.distance = j;
                repair.deletions = deletions;
                repair.on_next = which == Which::Next;
            }
        }
    }

    fn secondary_recovery(
        &mut self,
        which: Which,
        stack_top: i32,
        last_index: i32,
        repair: &mut Secondary,
    ) {
        let tables = self.tables;
        let mut previous = self.buffer[2];
        let mut deletions = 0;
        let mut top = stack_top;
        while top >= 0 && repair.deletions >= deletions && !self.src.exhausted() {
            if self.location[top as usize] < previous {
                deletions += 1;
            }
            previous = self.location[top as usize];
            let mut i = 2;
            while i <= last_index - MIN_DISTANCE + 1 && repair.deletions >= deletions + i - 1 {
                let token = self.lex.kind(self.buffer[i as usize]);
                let mut j = self.parse_check(which, top, token, i as usize + 1);
                if j == MAX_DISTANCE {
                    j = last_index;
                }
                let k = deletions + i - 1;
                if j - i + 1 > MIN_DISTANCE {
                    let gain = repair.distance - repair.deletions;
                    if k < repair.deletions
                        || j - k > gain
                        || repair.code == Code::Secondary && j - k == gain
                    {
                        repair.code = Code::Deletion;
                        repair.distance = j;
                        repair.stack_position = top;
                        repair.position = i as usize;
                        repair.deletions = k;
                        repair.on_next = which == Which::Next;
                    }
                }
                let state = self.state(which, top);
                for &symbol in tables.nasr[tables.nasi(state)..]
                    .iter()
                    .take_while(|&&s| s != 0)
                {
                    let symbol = i32::from(symbol) + NT_OFFSET;
                    let mut j = self.parse_check(which, top, symbol, i as usize);
                    if j == MAX_DISTANCE {
                        j = last_index;
                    }
                    if j - i + 1 > MIN_DISTANCE
                        && (k < repair.deletions || j - k > repair.distance - repair.deletions)
                    {
                        repair.code = Code::Secondary;
                        repair.symbol = symbol;
                        repair.distance = j;
                        repair.stack_position = top;
                        repair.position = i as usize;
                        repair.deletions = k;
                        repair.on_next = which == Which::Next;
                    }
                }
                i += 1;
            }
            top -= 1;
        }
    }

    fn secondary_diagnosis(&mut self, repair: &mut Secondary) {
        if repair.code == Code::Scope {
            if repair.stack_position < self.top {
                let name = self.terminal(ERROR_SYMBOL);
                let location = self.location[repair.stack_position as usize];
                self.report(Code::Deletion, name, location, self.buffer[1], 0);
            }
            repair.symbol = self.report_scopes(self.buffer[1], repair.position);
            return;
        }
        let state = self.stack[repair.stack_position as usize];
        let name = match repair.code {
            Code::Secondary => self.non_terminal_name(state, repair.symbol, repair.position),
            _ => self.terminal(ERROR_SYMBOL),
        };
        let location = self.location[repair.stack_position as usize];
        let last = self.buffer[repair.position - 1];
        self.report(repair.code, name, location, last, 0);
        self.top = repair.stack_position;
    }

    fn parse_check(&mut self, which: Which, stack_top: i32, first: i32, position: usize) -> i32 {
        let tables = self.tables;
        let mut act = self.state(which, stack_top);
        let mut max_pos;
        let mut index;
        let mut token;
        if first > NT_OFFSET {
            self.temp_top = stack_top;
            max_pos = stack_top;
            index = position as i32;
            token = self.lex.kind(self.buffer[position]);
            act = tables.nt_action(act, first - NT_OFFSET);
            if act <= NUM_RULES {
                loop {
                    self.temp_top -= tables.pops(act);
                    if tables.rules_compliance[act as usize] > self.level {
                        return 0;
                    }
                    let lhs = tables.lhs(act);
                    act = tables.nt_action(self.above(which, max_pos), lhs);
                    if act > NUM_RULES {
                        break;
                    }
                }
                max_pos = max_pos.min(self.temp_top);
            }
        } else {
            self.temp_top = stack_top - 1;
            max_pos = self.temp_top;
            index = position as i32 - 1;
            token = first;
        }
        loop {
            self.src.tick(1);
            self.temp_top += 1;
            if self.temp_top as usize >= self.length {
                return index;
            }
            self.temp[self.temp_top as usize] = act;
            act = tables.t_action(act, token);
            if act <= NUM_RULES {
                self.temp_top -= 1;
            } else if !(ACCEPT_ACTION..=ERROR_ACTION).contains(&act) {
                if index == MAX_DISTANCE {
                    return index;
                }
                index += 1;
                token = self.lex.kind(self.buffer[index as usize]);
                if act < ACCEPT_ACTION {
                    continue;
                }
                act -= ERROR_ACTION;
            } else if act == ACCEPT_ACTION {
                return MAX_DISTANCE;
            } else {
                return index;
            }
            loop {
                self.temp_top -= tables.pops(act);
                if tables.rules_compliance[act as usize] > self.level {
                    return 0;
                }
                let lhs = tables.lhs(act);
                act = tables.nt_action(self.above(which, max_pos), lhs);
                if act > NUM_RULES {
                    break;
                }
            }
            max_pos = max_pos.min(self.temp_top);
        }
    }

    fn edit(&mut self, code: Code, name: i32, start: u32, end: u32, completed: i32) {
        let tables = self.tables;
        let named = name > 0 && !tables.readable_name[name as usize].is_empty();
        let (start, over, tokens) = match code {
            Code::Eof => return,
            Code::Deletion | Code::Misplaced => (start, true, Some(Vec::new())),
            Code::Scope => {
                if completed != 0 && !tables.repairs(completed as usize) {
                    return;
                }
                let suffix = usize::from(tables.scope_suffix[-name as usize]);
                let rhs = tables.scope_rhs[suffix..].iter().take_while(|&&s| s != 0);
                let all: Option<Vec<_>> = rhs.map(|&s| tables.inserted(usize::from(s))).collect();
                (end, false, all.map(|all| all.concat()))
            }
            Code::Before => (start + 1, false, tables.inserted(name.max(0) as usize)),
            Code::Insertion => (end, false, tables.inserted(name.max(0) as usize)),
            _ if !named => (start, true, Some(Vec::new())),
            _ => (start, true, tables.inserted(name as usize)),
        };
        let Some(mut tokens) = tokens else {
            return;
        };
        let removed = over && tokens.is_empty();
        tokens.retain(|&token| token != super::token::RESTRICTED_RECORD);
        if removed || !tokens.is_empty() {
            self.edits.push(Edit {
                start,
                end,
                over,
                tokens,
            });
        }
    }

    fn report(&mut self, code: Code, name: i32, left: i32, right: i32, completed: i32) {
        let tables = self.tables;
        let left = left.min(right);
        let several = left < right;
        let label = match name >= 0 {
            true => tables.readable_name[name as usize].as_str(),
            false => "",
        };
        let mut inserted = String::new();
        let mut start = self.lex.start(right);
        if several && code != Code::Scope {
            start = match self.lex.holds(left) {
                true => self.lex.start(left.max(1)),
                false if left == self.error_token => self.error_start,
                false => {
                    let all = 0..=self.top.max(0) as usize;
                    let found = all.rev().find(|&i| self.location[i] == left);
                    found.map_or(start, |i| self.location_start[i])
                }
            };
        }
        if code == Code::Scope {
            let suffix = usize::from(tables.scope_suffix[-name as usize]);
            let rhs = tables.scope_rhs[suffix..].iter().take_while(|&&s| s != 0);
            let names = rhs.map(|&s| tables.readable_name[usize::from(s)].as_str());
            inserted = names.collect::<Vec<_>>().join(" ");
        }
        let end = self.lex.end(right);
        self.edit(code, name, start, end, completed);
        let kind = self.lex.kind(right);
        let source = self.lex.name(right);
        let completed = (completed != 0).then(|| tables.readable_name[completed as usize].as_str());
        let repair = Repair {
            code,
            name: label,
            inserted,
            completed,
            token: (!several).then_some((kind, source)),
            start,
            end: self.lex.end(right),
        };
        if let Some(problem) = report::problem(tables, &repair, self.end_name) {
            self.problems.push(problem);
        }
    }
}
