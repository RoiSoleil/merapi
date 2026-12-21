use std::io::Write;
use std::time::{Duration, Instant};

thread_local! {
    static STARTED: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn start() {
    STARTED.with(|s| s.set(Some(Instant::now())));
}

pub(crate) struct Times {
    enabled: bool,
    started: Option<Instant>,
    last: Option<Instant>,
    phases: Vec<(&'static str, Duration)>,
    details: Vec<(String, Detail)>,
}

enum Detail {
    Elapsed(Duration),
    Count(u64),
}

impl Times {
    pub(crate) fn new(enabled: bool) -> Times {
        if !enabled {
            return Times {
                enabled,
                started: None,
                last: None,
                phases: Vec::new(),
                details: Vec::new(),
            };
        }
        let now = Instant::now();
        let started = STARTED.with(|s| s.get()).unwrap_or(now);
        let mut times = Times {
            enabled,
            started: Some(started),
            last: Some(now),
            phases: Vec::new(),
            details: Vec::new(),
        };
        times.add("arguments", now - started);
        times
    }

    fn add(&mut self, phase: &'static str, elapsed: Duration) {
        match self.phases.iter_mut().find(|(name, _)| *name == phase) {
            Some((_, total)) => *total += elapsed,
            None => self.phases.push((phase, elapsed)),
        }
    }

    pub(crate) fn host(&mut self, phases: &[(String, u64)], counts: &[(String, u64)]) {
        if !self.enabled {
            return;
        }
        for (name, nanos) in phases {
            let elapsed = Duration::from_nanos(*nanos);
            let name = format!("probe.{name}");
            match self.details.iter_mut().find(|(n, _)| *n == name) {
                Some((_, Detail::Elapsed(total))) => *total += elapsed,
                _ => self.details.push((name, Detail::Elapsed(elapsed))),
            }
        }
        for (name, count) in counts {
            let name = format!("probe.{name}");
            match self.details.iter_mut().find(|(n, _)| *n == name) {
                Some((_, Detail::Count(total))) => *total += count,
                _ => self.details.push((name, Detail::Count(*count))),
            }
        }
    }

    pub(crate) fn mark(&mut self, phase: &'static str) {
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.add(phase, now - last);
        }
    }

    pub(crate) fn report(&mut self, out: &mut dyn Write, last_phase: &'static str) {
        if !self.enabled {
            return;
        }
        self.mark(last_phase);
        let Some(started) = self.started else {
            return;
        };
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let mut line = String::from("[merapi times]");
        for (name, elapsed) in &self.phases {
            line.push_str(&format!(" {name} {:.1} ms,", ms(*elapsed)));
        }
        for (name, detail) in &self.details {
            match detail {
                Detail::Elapsed(elapsed) => {
                    line.push_str(&format!(" {name} {:.1} ms,", ms(*elapsed)))
                }
                Detail::Count(count) => line.push_str(&format!(" {name} {count},")),
            }
        }
        line.push_str(&format!(" total {:.1} ms", ms(started.elapsed())));
        let _ = writeln!(out, "{line}");
        self.enabled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_times_print_nothing() {
        let mut times = Times::new(false);
        times.mark("parse");
        let mut out = Vec::new();
        times.report(&mut out, "generate");
        assert!(out.is_empty());
    }

    #[test]
    fn phases_accumulate_in_first_seen_order() {
        start();
        let mut times = Times::new(true);
        times.mark("parse");
        times.mark("enter");
        times.mark("parse");
        let mut out = Vec::new();
        times.report(&mut out, "generate");
        let text = String::from_utf8(out).unwrap();
        let names: Vec<&str> = text
            .trim_start_matches("[merapi times] ")
            .split(", ")
            .map(|p| p.split(' ').next().unwrap())
            .collect();
        assert_eq!(names, ["arguments", "parse", "enter", "generate", "total"]);
    }

    #[test]
    fn host_details_follow_the_phases() {
        start();
        let mut times = Times::new(true);
        times.mark("probe");
        let phases = [
            ("prelude".to_string(), 2_000_000),
            ("emulate".to_string(), 500_000),
        ];
        let counts = [("elements.fast".to_string(), 3)];
        times.host(&phases, &counts);
        times.host(&phases[..1], &counts);
        let mut out = Vec::new();
        times.report(&mut out, "finish");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains(" probe "), "{text}");
        assert!(text.contains(" probe.prelude 4.0 ms,"), "{text}");
        assert!(text.contains(" probe.emulate 0.5 ms,"), "{text}");
        assert!(text.contains(" probe.elements.fast 6,"), "{text}");
        assert!(!text.contains(" processing "), "{text}");
        let names: Vec<&str> = text
            .trim_start_matches("[merapi times] ")
            .split(", ")
            .map(|p| p.split(' ').next().unwrap())
            .collect();
        assert_eq!(names.first(), Some(&"arguments"));
        assert_eq!(names.last(), Some(&"total"));
        assert_eq!(names.iter().position(|n| *n == "probe.prelude"), Some(3));
    }
}
