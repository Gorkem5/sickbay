use crate::book::Book;
use crate::interp::{Outcome, DEFAULT_QUEUE};
use std::collections::BTreeMap;

pub struct Row<'a> {
    pub book: &'a Book,
    pub outcome: Outcome,
}

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{:.1}", n)
    }
}

// queue -> rows, rows sorted by priority desc then id
fn group<'r, 'a>(rows: &'r [Row<'a>]) -> BTreeMap<&'r str, Vec<&'r Row<'a>>> {
    let mut groups: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        groups.entry(r.outcome.state.queue.as_str()).or_default().push(r);
    }
    for v in groups.values_mut() {
        v.sort_by(|a, b| {
            b.outcome
                .state
                .priority
                .partial_cmp(&a.outcome.state.priority)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.book.id.cmp(&b.book.id))
        });
    }
    groups
}

pub fn text(rows: &[Row]) -> String {
    let groups = group(rows);
    let mut out = String::new();

    // default queue goes last, it's the boring one
    let mut names: Vec<&str> = groups.keys().copied().filter(|q| *q != DEFAULT_QUEUE).collect();
    if groups.contains_key(DEFAULT_QUEUE) {
        names.push(DEFAULT_QUEUE);
    }

    for q in names {
        let items = &groups[q];
        out.push_str(&format!("== {} ({}) ==\n", q, items.len()));
        for r in items {
            let st = &r.outcome.state;
            let mut line = format!(
                "  {:<6} {} ({})",
                r.book.id,
                r.book.title,
                fmt_num(r.book.year)
            );
            if st.priority != 0.0 || st.minutes != 0.0 {
                line.push_str(&format!("  pri {}", fmt_num(st.priority)));
            }
            if st.minutes != 0.0 {
                line.push_str(&format!("  {} min", fmt_num(st.minutes)));
            }
            if !st.tags.is_empty() {
                line.push_str(&format!("  [{}]", st.tags.join(", ")));
            }
            out.push_str(&line);
            out.push('\n');
            for n in &st.notes {
                out.push_str(&format!("         - {}\n", n));
            }
        }
        out.push('\n');
    }

    let repair = rows.iter().filter(|r| r.outcome.state.queue != DEFAULT_QUEUE).count();
    let minutes: f64 = rows.iter().map(|r| r.outcome.state.minutes).sum();
    out.push_str(&format!(
        "{} books, {} need attention, about {} minutes of bench time\n",
        rows.len(),
        repair,
        fmt_num(minutes)
    ));
    out
}
