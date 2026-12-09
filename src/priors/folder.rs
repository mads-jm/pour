//! Match a module's folder template against the folder names in the vault,
//! so the priors corpus finds captures in every folder a token could have
//! produced, not a literal `Coffee/%Y` that never exists (#35).
//!
//! The template is the folder part of the module's `path`
//! ([`super::module_directory`]). It is split into `/` segments. A segment
//! with no tokens is a literal folder name. A segment with tokens becomes a
//! pattern that accepts the names those tokens could render to:
//!
//! - A numeric strftime specifier accepts exactly the digits chrono writes
//!   for it (`%Y` four, `%m` two), so `Coffee/%Y` accepts `2026` but not
//!   `Beans`. The space-padded ones (`%e`, `%k`, `%l`) also accept a space.
//! - A name specifier (`%b`, `%A`, `%p`, ...) accepts one or more letters.
//! - A composite specifier (`%F`, `%D`, `%T`, ...) is read as the specifiers
//!   it stands for, so `%D` (`%m/%d/%y`) spans three folder levels.
//! - Any other specifier (`%Z`, `%s`, `%f`, ...) and every `{{...}}` token
//!   accepts any text. A `{{field}}` matches every value the field could
//!   hold, whatever the form currently holds.
//!
//! `%` follows the write-time rule in `output::template`: a `%` that does not
//! start a specifier chrono knows stays a literal `%`, and `%%` is one `%`.

/// One matching unit of a folder segment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// Exactly this character.
    Lit(char),
    /// One ASCII digit.
    Digit,
    /// One ASCII digit or a space (chrono's space padding).
    PadDigit,
    /// One or more ASCII letters.
    Letters,
    /// Any run of characters, empty included.
    Any,
    /// A `/` folder separator. Only present while tokenizing.
    Sep,
}

/// One `/`-separated level of a folder template.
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
    pub fn parse(folder: &str) -> FolderTemplate {
        let mut pieces = Vec::new();
        tokenize(folder, &mut pieces);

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

/// The specifiers `output::template::escape_nonspecifier_percent` lets
/// through to chrono, mapped to what they render. `None` means the `%` is a
/// literal at write time. `%%` is handled by the caller.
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

/// Turn a folder template into pieces, `/` included as [`Piece::Sep`].
fn tokenize(template: &str, out: &mut Vec<Piece>) {
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];

        if c == '/' {
            out.push(Piece::Sep);
            i += 1;
            continue;
        }

        if c == '{' && chars.get(i + 1) == Some(&'{') {
            let rest: String = chars[i + 2..].iter().collect();
            if let Some(end) = rest.find("}}") {
                out.push(Piece::Any);
                i += 2 + rest[..end].chars().count() + 2;
                continue;
            }
        }

        if c != '%' {
            out.push(Piece::Lit(c));
            i += 1;
            continue;
        }

        match chars.get(i + 1).copied() {
            Some('%') => {
                out.push(Piece::Lit('%'));
                i += 2;
            }
            // `%:z`, `%#z`, `%.3f`, `%3f`: a modifier run ending at the
            // specifier letter. Only the time-zone and fraction specifiers
            // take one, so the whole run matches anything.
            Some(':' | '#' | '.' | '3' | '6' | '9') => {
                out.push(Piece::Any);
                i += 2;
                while i < chars.len() && !chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                i += 1;
            }
            Some(n) => match spec(n) {
                Some(Spec::Digits(k)) => {
                    out.extend(std::iter::repeat_n(Piece::Digit, k));
                    i += 2;
                }
                Some(Spec::Padded(k)) => {
                    out.extend(std::iter::repeat_n(Piece::PadDigit, k));
                    i += 2;
                }
                Some(Spec::Letters) => {
                    out.push(Piece::Letters);
                    i += 2;
                }
                Some(Spec::Composite(seq)) => {
                    tokenize(seq, out);
                    i += 2;
                }
                Some(Spec::Any) => {
                    out.push(Piece::Any);
                    i += 2;
                }
                None => {
                    out.push(Piece::Lit('%'));
                    i += 1;
                }
            },
            None => {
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
        Piece::Letters => {
            let run = s.iter().take_while(|c| c.is_ascii_alphabetic()).count();
            (1..=run).any(|k| match_pieces(rest, &s[k..]))
        }
        Piece::Any => (0..=s.len()).any(|k| match_pieces(rest, &s[k..])),
        Piece::Sep => false,
    }
}
