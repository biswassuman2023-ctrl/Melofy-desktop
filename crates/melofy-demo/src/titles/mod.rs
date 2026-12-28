//! Invented names for songs, albums and artists.

mod scripts;
mod words;

pub use scripts::{OTHERS, Tongue};

use crate::rng::Rng;
use words::*;

fn put(out: &mut String, parts: &[&str]) {
    parts.iter().for_each(|p| out.push_str(p));
}

fn article(noun: &str) -> &'static str {
    if noun.starts_with(['A', 'E', 'I', 'O', 'U']) { "an " } else { "a " }
}

pub fn song(tongue: Tongue, rng: &mut Rng, out: &mut String) {
    // Artists who sing in another language have a few English titles too, as in real libraries.
    if tongue != Tongue::English && rng.percent(88) {
        return scripts::title(tongue, rng, out);
    }
    match rng.below(1000) {
        0..190 => put(out, &[rng.pick(ADJECTIVES), " ", rng.pick(NOUNS)]),
        190..320 => put(out, &[rng.pick(NOUNS), " ", rng.pick(PLACES)]),
        320..450 => deed(rng, out),
        450..570 => put(out, &[rng.pick(DOINGS), " the ", rng.pick(NOUNS)]),
        570..640 => two(rng, NOUNS, " ", out),
        640..690 => {
            let person = rng.pick(PEOPLE);
            put(out, &[rng.pick(NOUNS), " for ", article(person), person]);
        }
        690..750 => put(out, &[rng.pick(NUMBERS), " ", rng.pick(PLURALS)]),
        750..800 => out.push_str(rng.pick(NOUNS)),
        800..860 => put(out, &["The ", rng.pick(NOUNS), " ", rng.pick(HAPPENINGS)]),
        860..900 => put(out, &[rng.pick(TIMES), ", ", rng.pick(NOUNS)]),
        900..930 => two(rng, PLURALS, " and ", out),
        930..965 => put(out, &["What the ", rng.pick(PEOPLE), " Said About the ", rng.pick(NOUNS)]),
        965..985 => put(out, &[rng.pick(PLURALS), " ", rng.pick(PLACES)]),
        _ => long(rng, out),
    }
    if rng.percent(5) {
        out.push_str(rng.pick(ENDINGS));
    }
    if rng.below(300) == 0 {
        put(out, &[" ", rng.pick(EMOJI)]);
    }
}

pub fn album(tongue: Tongue, rng: &mut Rng, out: &mut String) {
    if tongue != Tongue::English {
        return scripts::title(tongue, rng, out);
    }
    match rng.below(100) {
        0..26 => put(out, &[rng.pick(ADJECTIVES), " ", rng.pick(NOUNS)]),
        26..38 => put(out, &[rng.pick(ADJECTIVES), " ", rng.pick(PLURALS)]),
        38..50 => put(out, &[rng.pick(NOUNS), " ", rng.pick(PLACES)]),
        50..58 => two(rng, NOUNS, " ", out),
        58..66 => put(out, &[rng.pick(NUMBERS), " ", rng.pick(PLURALS)]),
        66..73 => two(rng, PLURALS, " and ", out),
        73..79 => put(out, &["The ", rng.pick(NOUNS), " ", rng.pick(HAPPENINGS)]),
        79..85 => deed(rng, out),
        85..90 => put(out, &["Music for ", rng.pick(ADJECTIVES), " ", rng.pick(PLURALS)]),
        90..94 => put(out, &[rng.pick(TIMES), ", ", rng.pick(NOUNS)]),
        94..97 => out.push_str(rng.pick(NOUNS)),
        _ => long(rng, out),
    }
    if rng.below(200) == 0 {
        put(out, &[" ", rng.pick(EMOJI)]);
    }
}

pub fn artist(tongue: Tongue, rng: &mut Rng, out: &mut String) {
    if tongue != Tongue::English {
        return scripts::group(tongue, rng, out);
    }
    match rng.below(100) {
        0..42 => put(out, &[rng.pick(FIRST_NAMES), " ", rng.pick(LAST_NAMES)]),
        42..56 => put(out, &["The ", rng.pick(ADJECTIVES), " ", rng.pick(PLURALS)]),
        56..68 => two(rng, NOUNS, " ", out),
        68..78 => put(out, &[rng.pick(LAST_NAMES), " ", rng.pick(ENSEMBLES)]),
        78..86 => put(out, &[rng.pick(NOUNS), " ", rng.pick(ENSEMBLES)]),
        86..92 => two(rng, LAST_NAMES, " & ", out),
        92..96 => put(out, &[rng.pick(FIRST_NAMES), " and the ", rng.pick(PLURALS)]),
        _ => put(out, &[rng.pick(NUMBERS), " ", rng.pick(PLURALS)]),
    }
}

/// Two different words, "Kettle Observatory".
fn two(rng: &mut Rng, words: &[&str], joint: &str, out: &mut String) {
    let first = rng.below(words.len());
    let second = (first + 1 + rng.below(words.len() - 1)) % words.len();
    put(out, &[words[first], joint, words[second]]);
}

fn deed(rng: &mut Rng, out: &mut String) {
    put(out, &[rng.pick(SUBJECTS), " ", rng.pick(DEEDS)]);
}

/// Usually more than 90 characters.
fn long(rng: &mut Rng, out: &mut String) {
    put(out, &[rng.pick(LONG_STARTS), rng.pick(LONG_MIDDLES), rng.pick(LONG_ENDS)]);
}
