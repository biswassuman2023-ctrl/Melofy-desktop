//! Which line and which word is due. Pure functions of the audible position.

use std::time::Duration;

use melofy_api::{LyricLine, LyricWord, Lyrics, Timing};

use crate::text::right_to_left;

/// More lines than any song has; keeps a broken file from filling the window's memory.
const MAX_LINES: usize = 600;
const MAX_CHARS: usize = 1_000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Due {
    pub line: Option<usize>,
    /// Words before this one are sung.
    pub word: usize,
    /// Progress inside `word`, or `None` while no word is being sung.
    pub part: Option<f32>,
    /// When the next word or line starts or ends, if anything is still to come.
    pub next: Option<Duration>,
}

/// Sorts, limits and joins what cannot be drawn separately. Files are untrusted.
pub fn prepare(lyrics: &Lyrics) -> Lyrics {
    let mut lines: Vec<LyricLine> = lyrics.lines.iter().take(MAX_LINES).cloned().collect();
    if lyrics.timing != Timing::None {
        lines.sort_by_key(|line| line.start);
    }
    for line in &mut lines {
        if line.text.chars().count() > MAX_CHARS {
            line.text = line.text.chars().take(MAX_CHARS).collect();
            line.words.clear();
        }
        line.words = join_letters(std::mem::take(&mut line.words));
    }
    Lyrics { timing: lyrics.timing, lines, source: lyrics.source.clone() }
}

/// Letters of a joined script change their shape at a cut, so parts of one word stay together.
fn join_letters(words: Vec<LyricWord>) -> Vec<LyricWord> {
    let mut joined: Vec<LyricWord> = Vec::with_capacity(words.len());
    for word in words {
        match joined.last_mut() {
            Some(last)
                if !last.text.ends_with(char::is_whitespace)
                    && !word.text.starts_with(char::is_whitespace)
                    && right_to_left(&last.text) =>
            {
                last.text.push_str(&word.text);
                last.end = last.end.max(word.end);
            }
            _ => joined.push(word),
        }
    }
    joined
}

pub fn due(lyrics: &Lyrics, now: Duration) -> Due {
    if lyrics.timing == Timing::None {
        return Due::default();
    }
    let started = lyrics.lines.partition_point(|line| line.start <= now);
    let next_line = lyrics.lines.get(started).map(|line| line.start);
    let Some(index) = started.checked_sub(1) else {
        return Due { next: next_line, ..Due::default() };
    };
    let words = &lyrics.lines[index].words;
    let begun = words.iter().rposition(|word| word.start <= now).map_or(0, |i| i + 1);
    let current = begun.checked_sub(1).map(|i| (i, &words[i]));
    let singing = current.filter(|(_, word)| now < word.end);
    let part = singing.map(|(_, word)| {
        let length = word.end.saturating_sub(word.start).as_secs_f32().max(0.001);
        ((now - word.start).as_secs_f32() / length).clamp(0.0, 1.0)
    });
    let word_change = singing.map(|(_, word)| word.end).or(words.get(begun).map(|word| word.start));
    Due {
        line: Some(index),
        word: singing.map_or(begun, |(i, _)| i),
        part,
        next: [word_change, next_line].into_iter().flatten().filter(|at| *at > now).min(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn word(start: u64, end: u64, text: &str) -> LyricWord {
        LyricWord { start: ms(start), end: ms(end), text: text.into() }
    }

    fn song() -> Lyrics {
        let line = |words: Vec<LyricWord>| LyricLine {
            start: words[0].start,
            end: words[words.len() - 1].end,
            text: words.iter().map(|w| w.text.as_str()).collect(),
            words,
        };
        Lyrics {
            source: String::new(),
            timing: Timing::Word,
            lines: vec![
                line(vec![word(1000, 1400, "low "), word(1500, 2000, "tide")]),
                line(vec![word(4000, 5000, "again")]),
            ],
        }
    }

    #[test]
    fn before_the_first_line() {
        assert_eq!(due(&song(), ms(0)), Due { next: Some(ms(1000)), ..Due::default() });
    }

    #[test]
    fn inside_and_between_words() {
        let inside = due(&song(), ms(1200));
        assert_eq!((inside.line, inside.word), (Some(0), 0));
        assert!((inside.part.unwrap() - 0.5).abs() < 0.01);
        let between = due(&song(), ms(1450));
        assert_eq!((between.word, between.part, between.next), (1, None, Some(ms(1500))));
        let after = due(&song(), ms(3000));
        assert_eq!((after.line, after.word, after.part, after.next), (Some(0), 2, None, Some(ms(4000))));
    }

    #[test]
    fn after_the_end_nothing_is_due() {
        assert_eq!(due(&song(), ms(9000)).next, None);
    }

    #[test]
    fn joined_scripts_stay_in_one_piece() {
        let words = join_letters(vec![word(0, 1, "مر"), word(1, 2, "حبا "), word(2, 3, "بك")]);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "مرحبا ");
        assert_eq!(join_letters(vec![word(0, 1, "ra"), word(1, 2, "dio")]).len(), 2);
    }

    #[test]
    fn broken_times_do_not_panic() {
        let mut song = song();
        song.lines[0].words[0].end = ms(0);
        song.lines.reverse();
        let song = prepare(&song);
        for at in 0..6000 {
            due(&song, ms(at));
        }
    }
}
