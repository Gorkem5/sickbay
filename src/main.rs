#![allow(dead_code)]
mod ast;
mod book;
mod interp;
mod lexer;
mod parser;
mod report;

use std::env;
use std::fs;
use std::process;

const USAGE: &str = "sickbay - repair triage rules for returned library books

usage:
  sickbay run <rules.sb> <books.csv> [--year N]
";

struct Opts {
    positional: Vec<String>,
    year: f64,
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts { positional: vec![], year: 2026.0 };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--year" => {
                i += 1;
                let v = args.get(i).ok_or("--year needs a value")?;
                o.year = v.parse().map_err(|_| format!("bad year '{}'", v))?;
            }
            s if s.starts_with("--") => return Err(format!("unknown option {}", s)),
            _ => o.positional.push(a.clone()),
        }
        i += 1;
    }
    Ok(o)
}

fn load_program(path: &str) -> Result<ast::Program, String> {
    let src = fs::read_to_string(path).map_err(|e| format!("{}: {}", path, e))?;
    parser::parse(&src).map_err(|e| format!("{}:{}:{}: error: {}", path, e.line, e.col, e.msg))
}

fn run(opts: &Opts) -> Result<i32, String> {
    if opts.positional.len() != 3 {
        return Err("run needs <rules.sb> <books.csv>".into());
    }
    let prog = load_program(&opts.positional[1])?;
    let csv = fs::read_to_string(&opts.positional[2]).map_err(|e| format!("{}: {}", opts.positional[2], e))?;
    let books = book::parse_books(&csv).map_err(|e| format!("{}: {}", opts.positional[2], e))?;

    let it = interp::Interp::new(&prog, opts.year).map_err(|e| format!("{}: {}", opts.positional[1], e))?;
    let mut rows = Vec::new();
    // error message -> ids of the books that hit it
    let mut errors: Vec<(String, Vec<String>)> = Vec::new();
    for b in &books {
        match it.triage(b) {
            Ok(outcome) => rows.push(report::Row { book: b, outcome }),
            Err(e) => {
                let msg = e.to_string();
                match errors.iter_mut().find(|(m, _)| *m == msg) {
                    Some((_, ids)) => ids.push(b.id.clone()),
                    None => errors.push((msg, vec![b.id.clone()])),
                }
            }
        }
    }
    print!("{}", report::text(&rows));
    for (msg, ids) in &errors {
        let shown: Vec<&str> = ids.iter().take(5).map(|s| s.as_str()).collect();
        let more = if ids.len() > 5 { format!(" +{} more", ids.len() - 5) } else { String::new() };
        eprintln!("{}: {} (books: {}{})", opts.positional[1], msg, shown.join(", "), more);
    }
    Ok(if errors.is_empty() { 0 } else { 1 })
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let opts = match parse_opts(&args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("sickbay: {}", e);
            process::exit(2);
        }
    };
    let cmd = opts.positional.first().map(|s| s.as_str()).unwrap_or("");
    let result = match cmd {
        "run" => run(&opts),
        "" | "help" => {
            print!("{}", USAGE);
            Ok(0)
        }
        other => Err(format!("unknown command '{}'", other)),
    };
    match result {
        Ok(code) => process::exit(code),
        Err(e) => {
            eprintln!("sickbay: {}", e);
            process::exit(2);
        }
    }
}
