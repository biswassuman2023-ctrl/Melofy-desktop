//! Reader for Lyricsfile 1.0, the form in which LRCLIB keeps lyrics with word times.
//!
//! ```text
//! lines:
//! - text: 'a line'
//!   start_ms: 1200
//!   words:
//!   - text: 'a '
//!     start_ms: 1200
//! ```
//!
//! The format is YAML, of which only the plain form that programs write is understood: one key and
//! one value on each line. Anything else gives `None`, and the caller has the LRC text as well.

use melofy_api::Lyrics;

use crate::lyrics::{MAX_BYTES, MAX_LINE_CHARS, MAX_LINES, RawLine, clean, finish};

/// One day. Larger times are errors.
const MAX_TIME: i64 = 86_400_000;

#[derive(Default)]
struct Part {
    text: Option<String>,
    start: Option<i64>,
    end: Option<i64>,
}

#[derive(Default)]
struct Line {
    whole: Part,
    words: Vec<Part>,
}

/// The timed lines. `None` if there are none, or if the file is written in another way.
pub fn parse(text: &str) -> Option<Lyrics> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let mut lines: Vec<Line> = Vec::new();
    let mut inside = false;
    // Where the dashes of the lines stand, and those of the words of this line.
    let (mut outer, mut inner) = (None, None);
    for row in text.lines() {
        let rest = row.trim_start_matches(' ');
        if rest.trim().is_empty() || rest.starts_with('#') {
            continue;
        }
        let indent = row.len() - rest.len();
        let (dash, rest) = rest.strip_prefix("- ").map_or((false, rest), |rest| (true, rest));
        if !inside {
            inside = indent == 0 && rest.trim_end() == "lines:";
            continue;
        }
        if indent == 0 && !dash {
            break;
        }
        let (key, value) = pair(rest)?;
        if dash && indent == *outer.get_or_insert(indent) {
            if lines.len() == MAX_LINES {
                break;
            }
            lines.push(Line::default());
            inner = None;
        }
        let line = lines.last_mut()?;
        let at = indent + if dash { 2 } else { 0 };
        let part = if at == outer? + 2 {
            &mut line.whole
        } else {
            if dash && indent == *inner.get_or_insert(indent) && line.words.len() < MAX_LINE_CHARS {
                line.words.push(Part::default());
            }
            (at == inner? + 2).then_some(())?;
            line.words.last_mut()?
        };
        match key {
            "text" => part.text = Some(clean(&scalar(value)?)),
            "start_ms" => part.start = Some(time(value)?),
            "end_ms" if value != "null" => part.end = Some(time(value)?),
            _ => {}
        }
    }
    let raw = lines.into_iter().map(Line::raw).collect::<Option<Vec<_>>>()?;
    finish(raw, 0)
}

impl Line {
    fn raw(self) -> Option<RawLine> {
        let (text, start) = (self.whole.text?, self.whole.start?);
        let joined: String = self.words.iter().filter_map(|word| word.text.as_deref()).collect();
        // Words that do not give the line would show another text than the one that was meant.
        if joined.trim() != text.trim() || joined.trim().is_empty() {
            return Some(RawLine { start, pieces: vec![(start, text)], timed_words: false });
        }
        let mut pieces = Vec::with_capacity(self.words.len() + 1);
        for (index, word) in self.words.iter().enumerate() {
            pieces.push((word.start?, word.text.clone()?));
            let next = self.words.get(index + 1);
            let end = word.end.or(self.whole.end.filter(|_| next.is_none()));
            // A pause. Words that overlap follow each other instead.
            if let Some(end) = end.filter(|end| next.is_none_or(|next| next.start.is_some_and(|next| next > *end))) {
                pieces.push((end, String::new()));
            }
        }
        Some(RawLine { start, pieces, timed_words: true })
    }
}

fn pair(row: &str) -> Option<(&str, &str)> {
    let (key, value) = row.split_once(':')?;
    let known = !key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    (known && (value.is_empty() || value.starts_with(' '))).then_some((key, value.trim()))
}

fn time(value: &str) -> Option<i64> {
    value.parse().ok().filter(|ms| (0..=MAX_TIME).contains(ms))
}

fn scalar(value: &str) -> Option<String> {
    match value.chars().next()? {
        '\'' => {
            let inner = value.strip_prefix('\'')?.strip_suffix('\'')?;
            let single = inner.replace("''", "");
            (!single.contains('\'')).then(|| inner.replace("''", "'"))
        }
        // YAML and JSON write the usual escapes alike.
        '"' => unquote(value.strip_prefix('"')?.strip_suffix('"')?),
        // Blocks, references, tags, lists and maps.
        '|' | '>' | '&' | '*' | '!' | '[' | '{' | '%' | '@' | '`' => None,
        _ if value.contains(" #") => None,
        _ => Some(value.into()),
    }
}

fn unquote(inner: &str) -> Option<String> {
    let mut text = String::with_capacity(inner.len());
    let mut signs = inner.chars();
    while let Some(sign) = signs.next() {
        if sign == '"' {
            return None;
        }
        if sign != '\\' {
            text.push(sign);
            continue;
        }
        let digits = match signs.next()? {
            'n' | 't' | 'r' | 'N' | 'L' | 'P' => {
                text.push(' ');
                continue;
            }
            '_' => {
                text.push('\u{a0}');
                continue;
            }
            same @ ('"' | '\\' | '/' | ' ') => {
                text.push(same);
                continue;
            }
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => return None,
        };
        let code: String = signs.by_ref().take(digits).collect();
        text.push(char::from_u32(u32::from_str_radix(&code, 16).ok().filter(|_| code.len() == digits)?)?);
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use melofy_api::Timing;

    const FILE: &str = "version: '1.0'
metadata:
  title: Ferry
  instrumental: false
lines:
- text: '''Til the ferry''s in'
  start_ms: 1000
  end_ms: 2600
  words:
  - text: '''Til '
    start_ms: 1000
  - text: 'the '
    start_ms: 1200
    end_ms: 1300
  - text: \"ferry's \"
    start_ms: 1500
  - text: in
    start_ms: 2000
- text: whole line: no words
  start_ms: 4000
  end_ms: 5000
plain: |
  lines:
  - nothing: here
";

    fn ms(time: std::time::Duration) -> u128 {
        time.as_millis()
    }

    #[test]
    fn words_with_their_times_and_pauses() {
        let lyrics = parse(FILE).unwrap();
        assert_eq!((lyrics.timing, lyrics.lines.len()), (Timing::Word, 2));
        let first = &lyrics.lines[0];
        assert_eq!(first.text, "'Til the ferry's in");
        let times: Vec<_> = first.words.iter().map(|word| (ms(word.start), ms(word.end))).collect();
        assert_eq!(times, [(1000, 1200), (1200, 1300), (1500, 2000), (2000, 2600)]);
        assert_eq!((lyrics.lines[1].text.as_str(), lyrics.lines[1].words.len()), ("whole line: no words", 0));
    }

    #[test]
    fn the_indented_form_of_the_specification() {
        let text = "lines:\n  - text: 'Low tide'\n    start_ms: 5\n    words:\n      - text: 'Low '\n        start_ms: 5\n        end_ms: 9\n      - text: 'tide'\n        start_ms: 9\n";
        assert_eq!(parse(text).unwrap().lines[0].words.len(), 2);
    }

    #[test]
    fn words_that_do_not_give_the_line_are_left_out() {
        let text = FILE.replace("text: in\n", "text: out\n");
        let lyrics = parse(&text).unwrap();
        assert_eq!((lyrics.timing, lyrics.lines[0].text.as_str()), (Timing::Line, "'Til the ferry's in"));
    }

    #[test]
    fn what_is_not_understood_gives_nothing() {
        for bad in [
            "",
            "lines: []",
            "lines:\n- text: |\n    a\n  start_ms: 1",
            "lines:\n- text: a\n  start_ms: -1",
            "lines:\n- text: a",
            "lines:\n- text: 'a\n    b'\n  start_ms: 1",
            "lines:\n  start_ms: 1",
            "lines:\n- text: a\n     start_ms: 1",
            "lines:\n- text: \"a\\q\"\n  start_ms: 1",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(unquote("a\\u00e9\\\"\\x41"), Some("aé\"A".into()));
        assert_eq!(unquote("\\u00"), None);
    }
}
