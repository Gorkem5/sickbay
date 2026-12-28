use crate::ast::*;
use crate::interp::{BUILTINS, FIELDS, STATE_VARS};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Diag {
    pub line: usize,
    pub sev: Severity,
    pub msg: String,
}

struct Checker<'a> {
    prog: &'a Program,
    diags: Vec<Diag>,
    lets_seen: HashSet<String>,
    all_lets: HashSet<String>,
    used: HashSet<String>,
    // None = at least one `set queue` uses a non-literal, so we can't know
    queues_set: Option<HashSet<String>>,
}

pub fn check(prog: &Program) -> Vec<Diag> {
    let mut c = Checker {
        prog,
        diags: vec![],
        lets_seen: HashSet::new(),
        all_lets: prog.lets.iter().map(|l| l.name.clone()).collect(),
        used: HashSet::new(),
        queues_set: Some(HashSet::new()),
    };
    c.run();
    c.diags.sort_by_key(|d| d.line);
    c.diags
}

fn walk(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match e {
        Expr::Neg(i, _) | Expr::Not(i, _) => walk(i, f),
        Expr::Bin(_, l, r, _) => {
            walk(l, f);
            walk(r, f);
        }
        Expr::Call(_, args, _) => {
            for a in args {
                walk(a, f);
            }
        }
        _ => {}
    }
}

fn literal_kind(e: &Expr) -> Option<&'static str> {
    match e {
        Expr::Num(_) => Some("number"),
        Expr::Str(_) => Some("text"),
        Expr::Bool(_) => Some("boolean"),
        _ => None,
    }
}

impl<'a> Checker<'a> {
    fn err(&mut self, line: usize, msg: impl Into<String>) {
        self.diags.push(Diag {
            line,
            sev: Severity::Error,
            msg: msg.into(),
        });
    }

    fn warn(&mut self, line: usize, msg: impl Into<String>) {
        self.diags.push(Diag {
            line,
            sev: Severity::Warning,
            msg: msg.into(),
        });
    }

    fn run(&mut self) {
        let prog = self.prog;

        for l in &prog.lets {
            if FIELDS.contains(&l.name.as_str()) || STATE_VARS.contains(&l.name.as_str()) {
                self.err(l.line, format!("let '{}' shadows a built-in name", l.name));
            }
            if self.lets_seen.contains(&l.name) {
                self.err(l.line, format!("let '{}' is defined twice", l.name));
            }
            // lets can only see earlier lets, no book fields
            self.check_expr(&l.expr, false);
            self.lets_seen.insert(l.name.clone());
        }

        let mut names: HashMap<&str, usize> = HashMap::new();
        for r in &prog.rules {
            if let Some(first) = names.get(r.name.as_str()) {
                self.err(
                    r.line,
                    format!("rule \"{}\" already defined on line {}", r.name, first),
                );
            } else {
                names.insert(&r.name, r.line);
            }
            if let Some(w) = &r.when {
                self.check_expr(w, true);
            }
            self.check_block(&r.body);
        }

        // unreachable rules after an unconditional stop
        let mut stopper: Option<&Rule> = None;
        for r in &prog.rules {
            if let Some(s) = stopper {
                self.warn(
                    r.line,
                    format!(
                        "rule \"{}\" can never run, rule \"{}\" always stops first",
                        r.name, s.name
                    ),
                );
                continue;
            }
            if r.when.is_none() && r.body.iter().any(|s| matches!(s, Stmt::Stop { .. })) {
                stopper = Some(r);
            }
        }

        for l in &prog.lets {
            if !self.used.contains(&l.name) {
                self.warn(l.line, format!("let '{}' is never used", l.name));
            }
        }

        self.check_queue_names();
    }

    fn check_queue_names(&mut self) {
        let known = match &self.queues_set {
            Some(k) => k.clone(),
            None => return,
        };
        let prog = self.prog;
        let mut found: Vec<(usize, String)> = vec![];
        let mut visit = |e: &Expr| {
            if let Expr::Bin(BinOp::Eq | BinOp::Ne, l, r, line) = e {
                let pair = match (&**l, &**r) {
                    (Expr::Var(v, _), Expr::Str(s)) | (Expr::Str(s), Expr::Var(v, _))
                        if v == "queue" =>
                    {
                        Some(s)
                    }
                    _ => None,
                };
                if let Some(s) = pair {
                    if s != crate::interp::DEFAULT_QUEUE && !known.contains(s) {
                        found.push((*line, s.clone()));
                    }
                }
            }
        };
        for r in &prog.rules {
            if let Some(w) = &r.when {
                walk(w, &mut visit);
            }
            visit_block_exprs(&r.body, &mut visit);
        }
        for (line, s) in found {
            self.warn(
                line,
                format!(
                    "no rule ever sets queue to \"{}\", this test is always false",
                    s
                ),
            );
        }
    }

    fn check_block(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            match s {
                Stmt::Set { var, expr, line } => {
                    if !STATE_VARS.contains(&var.as_str()) {
                        self.err(
                            *line,
                            format!(
                                "can't set '{}' (you can set: {})",
                                var,
                                STATE_VARS.join(", ")
                            ),
                        );
                    }
                    if var == "queue" {
                        match expr {
                            Expr::Str(q) => {
                                if let Some(set) = &mut self.queues_set {
                                    set.insert(q.clone());
                                }
                            }
                            _ => self.queues_set = None,
                        }
                        if let Some(k) = literal_kind(expr) {
                            if k != "text" {
                                self.err(*line, format!("queue is text, but this is a {}", k));
                            }
                        }
                    } else if var == "priority" || var == "minutes" {
                        if let Some(k) = literal_kind(expr) {
                            if k != "number" {
                                self.err(*line, format!("{} is a number, but this is {}", var, k));
                            }
                        }
                    }
                    self.check_expr(expr, true);
                }
                Stmt::Add { var, expr, line } => {
                    if var != "priority" && var != "minutes" {
                        self.err(
                            *line,
                            format!("can't add to '{}' (only priority and minutes)", var),
                        );
                    }
                    if let Some(k) = literal_kind(expr) {
                        if k != "number" {
                            self.err(*line, format!("add needs a number, got {}", k));
                        }
                    }
                    self.check_expr(expr, true);
                }
                Stmt::Note { expr, .. } | Stmt::Tag { expr, .. } => self.check_expr(expr, true),
                Stmt::Stop { .. } => {}
                Stmt::If {
                    cond, then, els, ..
                } => {
                    self.check_expr(cond, true);
                    self.check_block(then);
                    self.check_block(els);
                }
            }
        }
    }

    fn check_expr(&mut self, e: &Expr, in_rule: bool) {
        let mut problems: Vec<(usize, String)> = vec![];
        let mut used: Vec<String> = vec![];
        let lets_seen = &self.lets_seen;
        let all_lets = &self.all_lets;
        walk(e, &mut |x| match x {
            Expr::Var(name, line) => {
                let known_let = if in_rule {
                    all_lets.contains(name)
                } else {
                    lets_seen.contains(name)
                };
                let is_builtin =
                    FIELDS.contains(&name.as_str()) || STATE_VARS.contains(&name.as_str());
                if known_let {
                    used.push(name.clone());
                } else if is_builtin && !in_rule {
                    problems.push((
                        *line,
                        format!("'{}' depends on the book, can't use it in a let", name),
                    ));
                } else if !is_builtin {
                    problems.push((*line, format!("unknown name '{}'", name)));
                }
            }
            Expr::Call(name, args, line) => match BUILTINS.iter().find(|(n, _, _)| n == name) {
                None => problems.push((*line, format!("unknown function '{}'", name))),
                Some((_, min, max)) => {
                    if args.len() < *min || args.len() > *max {
                        problems.push((
                            *line,
                            format!("{}() takes {} argument(s), got {}", name, min, args.len()),
                        ));
                    }
                }
            },
            _ => {}
        });
        for (line, msg) in problems {
            self.err(line, msg);
        }
        self.used.extend(used);
    }
}

fn visit_block_exprs(stmts: &[Stmt], f: &mut dyn FnMut(&Expr)) {
    for s in stmts {
        match s {
            Stmt::Set { expr, .. }
            | Stmt::Add { expr, .. }
            | Stmt::Note { expr, .. }
            | Stmt::Tag { expr, .. } => walk(expr, f),
            Stmt::Stop { .. } => {}
            Stmt::If {
                cond, then, els, ..
            } => {
                walk(cond, f);
                visit_block_exprs(then, f);
                visit_block_exprs(els, f);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;

    fn diags(src: &str) -> Vec<Diag> {
        check(&parse(src).unwrap())
    }

    fn msgs(src: &str) -> Vec<String> {
        diags(src).into_iter().map(|d| d.msg).collect()
    }

    #[test]
    fn clean_file() {
        let d = diags(
            "let x = 5\nrule \"a\" { when severity > x set queue = \"bench\" }\nrule \"b\" { when queue == \"bench\" add priority 1 }",
        );
        assert!(d.is_empty(), "{:?}", d);
    }

    #[test]
    fn unknown_names_and_functions() {
        let m = msgs("rule \"a\" { when sevrity > 1 and hass(damage, \"x\") and has(damage) }");
        assert!(m.iter().any(|s| s.contains("unknown name 'sevrity'")));
        assert!(m.iter().any(|s| s.contains("unknown function 'hass'")));
        assert!(m.iter().any(|s| s.contains("has() takes 2")));
    }

    #[test]
    fn bad_targets() {
        let m = msgs("rule \"a\" { set severity = 3 add queue 1 set priority = \"high\" }");
        assert_eq!(m.len(), 3, "{:?}", m);
    }

    #[test]
    fn duplicate_rules_and_lets() {
        let m = msgs("let a = 1\nlet a = 2\nrule \"r\" { stop }\nrule \"r\" { stop }");
        assert!(m.iter().any(|s| s.contains("let 'a' is defined twice")));
        assert!(m.iter().any(|s| s.contains("already defined on line 3")));
    }

    #[test]
    fn unreachable_after_stop() {
        let d = diags("rule \"a\" { set queue = \"x\" stop }\nrule \"b\" { add priority 1 }");
        assert!(
            d.iter()
                .any(|d| d.sev == Severity::Warning && d.msg.contains("can never run"))
        );
    }

    #[test]
    fn conditional_stop_is_fine() {
        let d = diags("rule \"a\" { when severity > 3 stop }\nrule \"b\" { add priority 1 }");
        assert!(d.is_empty());
    }

    #[test]
    fn unused_let_and_let_with_field() {
        let m = msgs("let a = 1\nlet b = value * 2\nrule \"r\" { stop }");
        assert!(m.iter().any(|s| s.contains("'a' is never used")));
        assert!(m.iter().any(|s| s.contains("depends on the book")));
    }

    #[test]
    fn queue_typo_warning() {
        let m = msgs(
            "rule \"a\" { set queue = \"bench\" }\nrule \"b\" { when queue == \"bnch\" add priority 1 }",
        );
        assert_eq!(m.len(), 1);
        assert!(m[0].contains("\"bnch\""));
    }

    #[test]
    fn example_rules_are_clean() {
        let d = diags(include_str!("../examples/rules.sb"));
        assert!(d.is_empty(), "{:?}", d);
    }
}
