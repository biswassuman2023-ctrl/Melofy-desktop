//! Reader for LRC lyrics with line times and the common extension for word times.
//!
//! ```text
//! [offset:+200]                                all times 200 ms earlier
//! [00:12.00]a whole line
//! [00:12.00][01:30.00]a line that comes twice
//! [00:12.00]<00:12.00>word <00:12.40>by <00:12.80>word<00:13.50>
//! [00:15.00]                                   ends the line before
//! ```
//!
//! A word ends where the next time stands. Two times in a row are therefore a pause after a word.
//! Whatever is not understood is skipped; a file without any times becomes plain text.

use std::time::Duration;

use melofy_api::{LyricLine, LyricWord, Lyrics, Timing};

/// Real files have some kilobytes. The limits keep a hostile one cheap.
pub const MAX_BYTES: usize = 1 << 20;
pub const MAX_LINES: usize = 5_000;
pub const MAX_LINE_CHARS: usize = 2_000;
const MAX_STAMPS: usize = 64;
/// Ten minutes in milliseconds. Larger offsets are typing errors.
const MAX_OFFSET: i64 = 600_000;

/// A last word or line without an end is shown for this long: about one slow breath.
const OPEN_WORD: i64 = 1_000;
const OPEN_LINE: i64 = 5_000;

pub(crate) struct RawLine {
    /// Milliseconds.
    pub start: i64,
    /// Text pieces, each from its time to the next one.
    pub pieces: Vec<(i64, String)>,
    pub timed_words: bool,
}

/// `None` if there is nothing to show or the file is too large to be lyrics.
pub fn parse(bytes: &[u8]) -> Option<Lyrics> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    // Files of Windows end a line with two signs, which must not count as an empty line between.
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let mut offset = 0;
    let mut timed: Vec<RawLine> = Vec::new();
    let mut plain: Vec<&str> = Vec::new();
    for line in text.split(['\n', '\r']) {
        let (stamps, rest) = take_stamps(line.trim());
        if stamps.is_empty() {
            match tag(rest) {
                Some(("offset", value)) => offset = value.trim().parse::<i64>().unwrap_or(0),
                Some(_) => {}
                None if plain.len() < MAX_LINES => plain.push(rest),
                None => {}
            }
            continue;
        }
        let (pieces, timed_words) = split_words(stamps[0], rest);
        for &start in &stamps {
            if timed.len() >= MAX_LINES {
                break;
            }
            // Word times belong to the first stamp. A repeated line moves them along.
            let shifted = pieces.iter().map(|(at, t)| (at + start - stamps[0], t.clone())).collect();
            timed.push(RawLine { start, pieces: shifted, timed_words });
        }
    }
    if timed.is_empty() {
        return plain_text(&plain);
    }
    // A positive offset means "show earlier".
    finish(timed, offset.clamp(-MAX_OFFSET, MAX_OFFSET))
}

fn plain_text(lines: &[&str]) -> Option<Lyrics> {
    let first = lines.iter().position(|l| !l.is_empty())?;
    let last = lines.iter().rposition(|l| !l.is_empty())?;
    let lines = lines[first..=last].iter().map(|line| LyricLine {
        start: Duration::ZERO,
        end: Duration::ZERO,
        text: clean(line),
        words: Vec::new(),
    });
    Some(Lyrics { timing: Timing::None, lines: lines.collect(), source: String::new() })
}

/// Sorts, applies the offset and gives every line and word an end.
pub(crate) fn finish(mut raw: Vec<RawLine>, offset: i64) -> Option<Lyrics> {
    raw.sort_by_key(|line| line.start);
    let mut timing = Timing::Line;
    let mut lines = Vec::with_capacity(raw.len());
    for (i, line) in raw.iter().enumerate() {
        let start = line.start;
        // Lines with the same time, for example a translation, share their end.
        let next = raw[i + 1..].iter().map(|l| l.start).find(|s| *s > start);
        let time = |ms: i64| Duration::from_millis((ms - offset).max(0) as u64);
        if !line.timed_words {
            let text: String = line.pieces.iter().map(|(_, t)| t.as_str()).collect();
            if !text.trim().is_empty() {
                let end = next.unwrap_or(start + OPEN_LINE);
                lines.push(LyricLine { start: time(start), end: time(end), text: text.trim().into(), words: vec![] });
            }
            continue;
        }
        let words = finish_words(line, next);
        let Some(end) = words.last().map(|w| w.1) else { continue };
        timing = Timing::Word;
        let words: Vec<LyricWord> = words
            .into_iter()
            .map(|(start, end, text)| LyricWord { start: time(start), end: time(end), text })
            .collect();
        let text = words.iter().map(|w| w.text.as_str()).collect();
        lines.push(LyricLine { start: time(start), end: time(end), text, words });
    }
    (!lines.is_empty()).then_some(Lyrics { timing, lines, source: String::new() })
}

/// Start, end and text of each word. Times never run backwards and stay inside the line.
fn finish_words(line: &RawLine, next_line: Option<i64>) -> Vec<(i64, i64, String)> {
    let limit = next_line.unwrap_or(i64::MAX);
    let mut words: Vec<(i64, i64, String)> = Vec::with_capacity(line.pieces.len());
    let mut now = line.start;
    for (i, (at, text)) in line.pieces.iter().enumerate() {
        now = now.max(*at).min(limit);
        let end = line.pieces.get(i + 1).map_or(now + OPEN_WORD, |(next, _)| *next).max(now).min(limit);
        if text.trim().is_empty() {
            // Only a pause. Its spaces belong to the word before.
            if let Some(last) = words.last_mut() {
                last.2.push_str(text);
            }
        } else {
            words.push((now, end, text.clone()));
        }
    }
    if let Some(first) = words.first_mut() {
        first.2 = first.2.trim_start().into();
    }
    if let Some(last) = words.last_mut() {
        last.2 = last.2.trim_end().into();
    }
    words
}

/// Reads the times at the start of a line.
fn take_stamps(mut rest: &str) -> (Vec<i64>, &str) {
    let mut stamps = Vec::new();
    while let Some((time, after)) = bracketed(rest, '[', ']') {
        if stamps.len() < MAX_STAMPS {
            stamps.push(time);
        }
        rest = after.trim_start();
    }
    (stamps, rest)
}

/// Splits at `<mm:ss.xx>`. The second value tells whether there was any.
fn split_words(line_start: i64, text: &str) -> (Vec<(i64, String)>, bool) {
    let mut pieces = vec![(line_start, String::new())];
    let mut left = MAX_LINE_CHARS;
    let mut timed = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if left == 0 {
            break;
        }
        // Counted for times as well, so that a line of nothing but times stays bounded.
        left -= 1;
        if let Some((time, after)) = bracketed(rest, '<', '>') {
            timed = true;
            pieces.push((time, String::new()));
            rest = after;
            continue;
        }
        if let (false, Some(piece)) = (c.is_control() && c != '\t', pieces.last_mut()) {
            piece.1.push(if c == '\t' { ' ' } else { c });
        }
        rest = &rest[c.len_utf8()..];
    }
    (pieces, timed)
}

/// A time in brackets at the start of `text`, and what follows it.
fn bracketed(text: &str, open: char, close: char) -> Option<(i64, &str)> {
    let inner = text.strip_prefix(open)?;
    // "999:59.999" is the longest form.
    let end = inner.bytes().take(11).position(|b| b == close as u8)?;
    Some((milliseconds(&inner[..end])?, &inner[end + 1..]))
}

/// `m:ss`, `mm:ss.x`, `mm:ss.xx`, `mm:ss.xxx`; also with a colon or comma before the fraction.
fn milliseconds(text: &str) -> Option<i64> {
    let (minutes, rest) = text.trim().split_once(':')?;
    let (seconds, fraction) = match rest.split_once(['.', ':', ',']) {
        Some((s, f)) => (s, f),
        None => (rest, ""),
    };
    let digits = |s: &str, max: usize| s.len() <= max && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(minutes, 3) || !digits(seconds, 2) || !digits(fraction, 3) {
        return None;
    }
    let minutes: i64 = minutes.parse().ok()?;
    let seconds: i64 = seconds.parse().ok().filter(|s| *s < 60)?;
    let fraction = match fraction.len() {
        0 => 0,
        n => fraction.parse::<i64>().ok()? * [100, 10, 1][n - 1],
    };
    Some((minutes * 60 + seconds) * 1000 + fraction)
}

/// `[ar:Harbour Static]`. Text such as `[Chorus]` is not a tag.
fn tag(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.strip_prefix('[')?.strip_suffix(']')?.split_once(':')?;
    let known = !key.is_empty() && key.len() <= 10 && key.bytes().all(|b| b.is_ascii_lowercase());
    (known || key == "#").then_some((key, value))
}

pub(crate) fn clean(line: &str) -> String {
    line.chars().filter(|c| !c.is_control()).take(MAX_LINE_CHARS).collect()
}
