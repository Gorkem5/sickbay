# sickbay

A small rule language for triaging damaged library books into repair queues.

The returns desk exports a CSV of books that came back damaged. You write a
rules file saying what should happen to what (water damage goes to isolation,
valuable old books go to the conservator, cheap hopeless ones get withdrawn),
and `sickbay` evaluates the rules for every book and prints a sorted repair
list. Everything is offline, no dependencies beyond the Rust standard library.

## Build

```
cargo build --release
cargo test
```

The binary ends up in `target/release/sickbay`.

## Usage

```
sickbay run <rules.sb> <books.csv> [--year N] [--format text|csv|json]
sickbay check <rules.sb>
sickbay why <rules.sb> <books.csv> <book id> [--year N]
```

- `run` evaluates the rules for every book and prints a report grouped by
  queue, highest priority first within each queue. By default queues appear
  alphabetically with `shelve` last.
  If a rule hits a runtime error the rest of the books are still reported and
  the exit code is 1.
- `check` does static checks on a rules file without needing any books.
  Errors give exit code 1, warnings don't.
- `why` shows, for one book, which rules fired or were skipped and what every
  rule changed. Handy for "why is this in the freezer queue?".
- `--year` sets the year used for `age` (default 2026).

### Example

```
$ sickbay run examples/rules.sb examples/returns.csv
== bench (10) ==
  B0013  Gruffalo Pop-Up (2019)  pri 50  95 min
         - high demand: 305 loans this year
         - pop-up mechanics, use the small tools
...
== isolate (4) ==
  B0001  The Cottage Garden Year (1931)  pri 100  30 min  [wet, rare]
         - bag it, check for mould before it touches other stock
...
21 books, 18 need attention, about 550 minutes of bench time
```

```
$ sickbay why examples/rules.sb examples/returns.csv B0021
rule "bench repairs": fired
  queue: shelve -> bench
  minutes: 0 -> 60
...
=> queue withdraw, priority 20, 0 min
```

## Books file

CSV with a header row. Required columns: `id`, `title`, `year`, `value`
(replacement cost), `loans` (loans in the last year), `severity` (1-5).
Optional: `damage` (`;` separated tags, lowercased on load), `binding`, `pages`.
Quoted fields are supported (`"Notes on Church Bells, Vol. 2"`). See
`examples/returns.csv`.

## The rules language

```
# comment
let rare_value = 150

rule "wet books" {
  when any_of(damage, "water", "mould")
  set queue = "isolate"
  add priority 60
  note "check for mould before shelving"
  tag "wet"
}
```

Every rule runs in file order for every book. A rule with a `when` only runs
if the condition is true. Later rules see what earlier rules did, so you can
write `when queue == "bench"`.

You can put urgent queues first with a single declaration before any lets or rules.

```
queues "isolate", "rebind", "shelve"
```

Text, CSV and JSON follow that order, skipping empty queues. Other queues
follow alphabetically, with `shelve` last unless you placed it explicitly.
Queue names are case-sensitive and each can appear only once in the list.
The declaration only affects the report. Rules still run in file order.

Statements:

| statement | meaning |
| --- | --- |
| `set queue = expr` | queue name (text). Default queue is `shelve` |
| `set priority = expr`, `set minutes = expr` | numbers, start at 0 |
| `add priority expr`, `add minutes expr` | add to the number |
| `note expr` / `tag expr` | append a note / tag (tags are de-duplicated) |
| `if cond { ... } else { ... }` | also `else if` |
| `stop` | no more rules for this book |

Values: numbers, `"text"` (escapes `\"`, `\\`, `\n`), `true`/`false`.
Operators: `+ - * /`, `== != < <= > >=`, `and or not`, and `x in y`
(item in list, or substring in text, case-insensitive for text).
`+` joins text if either side is text: `note "loans: " + loans`.

Book fields: `id title year value loans severity damage binding pages age`
(`damage` is a list). Changeable state you can also read: `queue priority minutes`.

Functions: `has(list, text)`, `any_of(list, a, b, ...)`, `all_of(list, a, b, ...)`,
`len(x)`, `min(a, b)`, `max(a, b)`, `lower(text)`, `contains(text, text)`.
List lookups are case-insensitive.

`let name = expr` defines a constant. It can use earlier lets but not book fields.

## Known limitations

- `check` only type-checks literals, so `set queue = severity` passes `check`
  and fails at runtime.
- Quoted CSV fields can't contain newlines.
- No `include`, so rule sets can't be shared between files.
- Only the numbers `priority` and `minutes` and the queue can be set; there are
  no user variables inside rules.

## License

MIT
