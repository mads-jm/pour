//! Match a module's folder template against the folder names in the vault,
//! so the priors corpus finds captures in every folder a token could have
//! produced, not a literal `Coffee/%Y` that never exists (#35).
//!
//! The template is the folder part of the module's `path`
//! ([`super::module_directory`]). It is split into segments at `/` and at
//! `\`, which the writer turns into `/` after substitution. A segment
//! with no tokens is a literal folder name. A segment with tokens becomes a
//! pattern that accepts the names those tokens could render to:
//!
//! - A numeric strftime specifier accepts exactly the digits chrono writes
//!   for it (`%Y` four, `%m` two), so `Coffee/%Y` accepts `2026` but not
//!   `Beans`. The space-padded ones (`%e`, `%k`, `%l`) also accept a space.
//! - A name specifier (`%b`, `%A`, `%p`, ...) accepts one or more letters.
//! - A composite specifier (`%F`, `%D`, `%T`, ...) is read as the specifiers
//!   it stands for, so `%D` (`%m/%d/%y`) spans three folder levels.
//! - `{{date}}` is read as `[vault].date_format` (default `%Y%m%d`), so
//!   `Journal/{{date}}` accepts `20261209` but not `archive`, and a `/` or
//!   `\` in the format spans folder levels as it does at write time. `{{time}}` is
//!   read as `%H:%M`.
//! - Any other specifier (`%Z`, `%s`, `%f`, `%:z`, ...) and every other
//!   `{{...}}` token accepts any text. A `{{field}}` matches every value the
//!   field could hold, whatever the form currently holds.
//!
//! `%` follows the write-time rule in `output::template`, through the same
//! table ([`specifier_len`]): a `%` that does not start a specifier in it
//! stays a literal `%`, and `%%` is one `%`. The date format is the one
//! exception. The writer hands it to chrono without the escape pass, so
//! inside `{{date}}` the chrono specifiers outside the table (`%j`, `%q`,
//! `%-d`, `%_d`, `%0d`) expand too.

use crate::output::template::specifier_len;

/// `{{date}}`'s format when `[vault].date_format` is unset. Matches the
/// writer's default in `output::template::render_path`.
const DEFAULT_DATE_FORMAT: &str = "%Y%m%d";

/// What `{{time}}` renders to at write time.
const TIME_FORMAT: &str = "%H:%M";

/// One matching unit of a folder segment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// Exactly this character.
    Lit(char),
    /// One ASCII digit.
    Digit,
    /// One ASCII digit or a space (chrono's space padding).
    PadDigit,
    /// One ASCII digit or nothing (chrono's `%-d`, which drops the padding).
    OptDigit,
    /// One or more ASCII letters.
    Letters,
    /// Any run of characters, empty included.
    Any,
    /// A `/` or `\` folder separator. Only present while tokenizing.
    Sep,
}

/// One level of a folder template, between `/` or `\` separators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// A folder name with no tokens, used as written.
    Literal(String),
    /// A segment with at least one token.
    Pattern(Pattern),
}

/// The pieces of a segment that holds a token. Opaque outside this module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(Vec<Piece>);

impl Segment {
    /// Whether `name` is a folder name this segment could have produced.
    pub fn matches(&self, name: &str) -> bool {
        match self {
            Segment::Literal(lit) => lit == name,
            Segment::Pattern(Pattern(pieces)) => {
                let chars: Vec<char> = name.chars().collect();
                match_pieces(pieces, &chars)
            }
        }
    }
}

/// A module's folder template, parsed into segments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderTemplate {
    pub segments: Vec<Segment>,
}

impl FolderTemplate {
    /// Parse the folder part of a module `path` (no filename). Empty segments
    /// (`a//b`, a leading `/`) are dropped, as a path join would drop them.
    ///
    /// `date_format` is `[vault].date_format`, which shapes `{{date}}`.
    pub fn parse(folder: &str, date_format: Option<&str>) -> FolderTemplate {
        let mut pieces = Vec::new();
        let date_format = date_format.unwrap_or(DEFAULT_DATE_FORMAT);
        tokenize(folder, date_format, Dialect::Path, &mut pieces);

        let segments = pieces
            .split(|p| *p == Piece::Sep)
            .filter(|seg| !seg.is_empty())
            .map(|seg| {
                let literal: Option<String> = seg
                    .iter()
                    .map(|p| match p {
                        Piece::Lit(c) => Some(*c),
                        _ => None,
                    })
                    .collect();
                match literal {
                    Some(name) => Segment::Literal(name),
                    None => Segment::Pattern(Pattern(seg.to_vec())),
                }
            })
            .collect();

        FolderTemplate { segments }
    }
}

/// What a strftime specifier character renders to, for matching.
enum Spec {
    /// Exactly this many digits.
    Digits(usize),
    /// This many digit-or-space characters.
    Padded(usize),
    /// One or more letters.
    Letters,
    /// Shorthand for this specifier sequence.
    Composite(&'static str),
    /// Anything.
    Any,
}

/// What a single-character specifier renders to. [`specifier_len`] decides
/// whether `%c` is a specifier at all; this only gives its shape. `%%` is
/// handled by the caller.
fn spec(c: char) -> Option<Spec> {
    Some(match c {
        'Y' | 'G' => Spec::Digits(4),
        'C' | 'y' | 'm' | 'd' | 'H' | 'I' | 'M' | 'S' | 'U' | 'W' | 'g' | 'V' => Spec::Digits(2),
        'u' | 'w' => Spec::Digits(1),
        'e' | 'k' | 'l' => Spec::Padded(2),
        'b' | 'B' | 'h' | 'a' | 'A' | 'p' | 'P' => Spec::Letters,
        'D' | 'x' => Spec::Composite("%m/%d/%y"),
        'F' => Spec::Composite("%Y-%m-%d"),
        'v' => Spec::Composite("%e-%b-%Y"),
        'R' => Spec::Composite("%H:%M"),
        'T' | 'X' => Spec::Composite("%H:%M:%S"),
        'r' => Spec::Composite("%I:%M:%S %p"),
        'c' => Spec::Composite("%a %b %e %H:%M:%S %Y"),
        'f' | 'Z' | 'z' | '+' | 's' | 't' | 'n' => Spec::Any,
        _ => return None,
    })
}

/// Which rule decides what a `%` starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    /// A module `path`: only [`specifier_len`]'s table, as the escape pass
    /// reads it at write time.
    Path,
    /// `[vault].date_format`, which the writer gives chrono unescaped, so
    /// every specifier chrono formats counts.
    Chrono,
}

/// The single-character specifiers chrono formats that the escape pass
/// leaves literal. Only [`Dialect::Chrono`] reads them.
fn chrono_only_spec(c: char) -> Option<Spec> {
    match c {
        'j' => Some(Spec::Digits(3)),
        'q' => Some(Spec::Digits(1)),
        _ => None,
    }
}

/// Push the pieces `spec` renders to, with chrono's padding modifier `pad`
/// (`-` none, `_` spaces, `0` zeros) applied to a numeric spec.
fn push_spec(
    spec: Spec,
    pad: Option<char>,
    date_format: &str,
    dialect: Dialect,
    out: &mut Vec<Piece>,
) {
    match (spec, pad) {
        (Spec::Digits(k) | Spec::Padded(k), Some('-')) => {
            out.push(Piece::Digit);
            out.extend(std::iter::repeat_n(Piece::OptDigit, k - 1));
        }
        (Spec::Digits(k) | Spec::Padded(k), Some('_')) | (Spec::Padded(k), None) => {
            out.extend(std::iter::repeat_n(Piece::PadDigit, k));
        }
        (Spec::Digits(k) | Spec::Padded(k), _) => {
            out.extend(std::iter::repeat_n(Piece::Digit, k));
        }
        (Spec::Letters, _) => out.push(Piece::Letters),
        (Spec::Composite(seq), _) => tokenize(seq, date_format, dialect, out),
        (Spec::Any, _) => out.push(Piece::Any),
    }
}

/// Turn a folder template into pieces, `/` and `\` included as
/// [`Piece::Sep`]. The writer turns `\` into `/` after every substitution,
/// so a `\` from the path or from `{{date}}` starts a folder level.
fn tokenize(template: &str, date_format: &str, dialect: Dialect, out: &mut Vec<Piece>) {
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];

        if c == '/' || c == '\\' {
            out.push(Piece::Sep);
            i += 1;
            continue;
        }

        if c == '{' && chars.get(i + 1) == Some(&'{') {
            let rest: String = chars[i + 2..].iter().collect();
            if let Some(end) = rest.find("}}") {
                // Inside the date format, a `{{...}}` is whatever the later
                // substitution passes make of it, so it matches anything.
                // That also keeps `{{date}}` from expanding into itself.
                match (dialect, &rest[..end]) {
                    (Dialect::Path, "date") => {
                        tokenize(date_format, date_format, Dialect::Chrono, out)
                    }
                    (Dialect::Path, "time") => {
                        tokenize(TIME_FORMAT, date_format, Dialect::Chrono, out)
                    }
                    _ => out.push(Piece::Any),
                }
                i += 2 + rest[..end].chars().count() + 2;
                continue;
            }
        }

        if c != '%' {
            out.push(Piece::Lit(c));
            i += 1;
            continue;
        }

        let rest: String = chars[i..].iter().collect();
        let next = chars.get(i + 1).copied();
        match (specifier_len(&rest), next) {
            (Some(2), Some('%')) => {
                out.push(Piece::Lit('%'));
                i += 2;
            }
            (Some(2), Some(n)) => {
                // A specifier added to the table before `spec` learns its
                // shape matches anything, never a literal `%`.
                push_spec(
                    spec(n).unwrap_or(Spec::Any),
                    None,
                    date_format,
                    dialect,
                    out,
                );
                i += 2;
            }
            // `%:z`, `%.3f`, `%3f`: the time-zone and fraction specifiers,
            // which match anything.
            (Some(len), _) => {
                out.push(Piece::Any);
                i += len;
            }
            (None, _) if dialect == Dialect::Chrono => {
                let (pad, letter, len) = match (next, chars.get(i + 2).copied()) {
                    (Some(p @ ('-' | '_' | '0')), Some(l)) => (Some(p), Some(l), 3),
                    (l, _) => (None, l, 2),
                };
                match letter.and_then(|l| spec(l).or_else(|| chrono_only_spec(l))) {
                    Some(shape) => {
                        push_spec(shape, pad, date_format, dialect, out);
                        i += len;
                    }
                    None => {
                        out.push(Piece::Lit('%'));
                        i += 1;
                    }
                }
            }
            (None, _) => {
                out.push(Piece::Lit('%'));
                i += 1;
            }
        }
    }
}

/// Backtracking match of `pieces` against all of `s`. Folder names are
/// short, so the worst case of several `Any` pieces stays cheap.
fn match_pieces(pieces: &[Piece], s: &[char]) -> bool {
    let Some((first, rest)) = pieces.split_first() else {
        return s.is_empty();
    };
    let one =
        |ok: fn(char) -> bool| s.first().is_some_and(|&c| ok(c)) && match_pieces(rest, &s[1..]);
    match first {
        Piece::Lit(lit) => s.first() == Some(lit) && match_pieces(rest, &s[1..]),
        Piece::Digit => one(|c| c.is_ascii_digit()),
        Piece::PadDigit => one(|c| c.is_ascii_digit() || c == ' '),
        Piece::OptDigit => one(|c| c.is_ascii_digit()) || match_pieces(rest, s),
        Piece::Letters => {
            let run = s.iter().take_while(|c| c.is_ascii_alphabetic()).count();
            (1..=run).any(|k| match_pieces(rest, &s[k..]))
        }
        Piece::Any => (0..=s.len()).any(|k| match_pieces(rest, &s[k..])),
        Piece::Sep => false,
    }
}
