//! The music itself, written for this demo.

use melofy_api::Lyrics;

use super::MADE;
use super::score::{Bed, Score, Singer, Voice};
use crate::{rng::Rng, verses};

/// Music without a gap, and the songs (places in `MADE`) that it is cut into.
pub struct Piece {
    pub songs: &'static [usize],
    pub score: Score,
}

impl Piece {
    pub fn seconds(&self) -> u32 {
        self.songs.iter().map(|i| u32::from(MADE[*i].seconds)).sum()
    }
}

pub fn all() -> Vec<Piece> {
    let piece = |songs, score: Score| Piece { songs, score: score.sorted() };
    vec![
        piece(&[0, 1], breakwater_and_low_tide_radio()),
        piece(&[4], lamplight()),
        piece(&[3], signal_loss()),
        piece(&[2], ferry_in_fog()),
        piece(&[5], paper_lanterns()),
        piece(&[7], thread_and_candle()),
        piece(&[6], tin_roof()),
    ]
}

/// A chord: tones for the pad, and the bass tone.
type Chord = (&'static [i32], i32);

// D major and its neighbours, placed so that each tone moves by a step at most.
const D: Chord = (&[57, 62, 66, 69], 38);
const BM: Chord = (&[57, 62, 66, 71], 35);
const G: Chord = (&[55, 62, 66, 71], 43);
const A: Chord = (&[57, 61, 64, 69], 45);
const A4: Chord = (&[57, 62, 64, 69], 45);
const FSM: Chord = (&[57, 61, 64, 66], 42);
const EM: Chord = (&[55, 59, 62, 66], 40);

/// One key for each word of "Low Tide Radio", line by line.
pub const RADIO_MELODY: [&[i32]; 25] = [
    &[62, 66, 69, 66, 64, 66],
    &[66, 69, 71, 69, 66, 64, 62],
    &[62, 67, 71, 71, 69, 67, 66],
    &[66, 69, 69, 66, 64, 62, 64],
    &[62, 66, 66, 69, 66, 64, 66],
    &[66, 71, 69, 66, 64, 62],
    &[62, 67, 69, 71, 74, 71],
    &[69, 71, 69, 66, 64, 66, 64],
    CHORUS[0],
    CHORUS[1],
    CHORUS[2],
    CHORUS[3],
    &[62, 66, 69, 66, 69, 66, 64],
    &[66, 71, 69, 66, 69, 66],
    &[62, 67, 69, 71, 69, 67, 66],
    &[66, 69, 69, 71, 69, 66, 64],
    &[67, 71, 74, 71, 69, 67],
    &[69, 73, 71, 69, 66, 64, 64],
    CHORUS[0],
    CHORUS[1],
    CHORUS[2],
    CHORUS[3],
    &[62, 67, 71, 69, 69, 71, 67, 66],
    &[66, 69, 71, 69, 66, 64],
    &[66, 64, 62],
];

const CHORUS: [&[i32]; 4] = [
    &[67, 71, 71, 74, 73, 71, 69],
    &[66, 69, 73, 69, 66, 69, 71, 69, 66],
    &[67, 69, 71, 74, 73, 69],
    &[69, 71, 69, 66, 64, 62],
];

/// One time line for both songs. Bar 0 is the start of "Low Tide Radio"; "Breakwater" fills the 32
/// bars before it. With 69 beats per minute, bar 23 begins at exactly 80 seconds: between "hums"
/// and "what".
fn breakwater_and_low_tide_radio() -> Score {
    let border = f64::from(MADE[0].seconds);
    let mut s = Score::new(border, 60.0 / 69.0, 4.0, Bed { gain: 0.5, bright: 0.07, swell: 9.7 });

    // Breakwater: a chord for each line of the text, and a phrase that hums along.
    for (i, bar) in (-32..-4).step_by(2).enumerate() {
        let (pad, bass) = [D, BM, G, A4][i % 4];
        s.pad(bar, 2.0, pad, 0.05);
        for bar in [bar, bar + 1] {
            if bar >= -29 {
                s.broken(Voice::Keys, bar, pad, &[0, 2, 1, 3, 2, 4, 3, 1], 0.1);
            }
            if bar >= -26 {
                s.add(Voice::Bass, bar, 0.0, 2.4, bass, 0.24, 0.0);
                s.add(Voice::Bass, bar, 2.5, 1.2, bass, 0.15, 0.0);
            }
            if (-24..-6).contains(&bar) {
                s.soft_drums(bar, 0.6);
            }
        }
    }
    let phrases: [&[(f64, f64, i32)]; 4] = [
        &[(0.0, 1.0, 69), (1.0, 1.0, 66), (2.0, 1.5, 69), (4.0, 2.5, 74)],
        &[(0.0, 1.0, 71), (1.0, 1.0, 69), (2.0, 1.5, 66), (4.0, 2.5, 64)],
        &[(0.0, 1.0, 67), (1.0, 1.0, 71), (2.0, 1.5, 69), (4.0, 2.5, 66)],
        &[(0.0, 1.5, 64), (1.5, 1.0, 66), (3.0, 3.5, 69)],
    ];
    for (i, bar) in [-26, -24, -22, -20, -14, -12, -10, -8].into_iter().enumerate() {
        // The line of the text and the chord both change every two bars.
        for (beat, beats, key) in phrases[i % 4] {
            s.add(Voice::Lead, bar, *beat, *beats, *key, 0.1, 0.1);
        }
    }

    // The border: a chord that lasts from four bars before to four bars after it, and an unbroken
    // figure above. Any gap or click between the files is easy to hear.
    s.pad(-4, 8.0, D.0, 0.06);
    s.add(Voice::Bass, -4, 0.0, 31.0, 38, 0.13, 0.0);
    for bar in -4..4 {
        s.broken(Voice::Keys, bar, D.0, &[0, 2, 1, 3, 2, 4, 3, 1], 0.1);
    }

    let verse = [D, D, BM, BM, G, G, A4, A];
    let chorus = [G, A, FSM, BM, G, A, D, D];
    let mut plan: Vec<(i32, Chord, f32)> = Vec::new();
    let mut section = |from: i32, chords: &[Chord], drums: f32| {
        plan.extend(chords.iter().enumerate().map(|(i, c)| (from + i as i32, *c, drums)));
    };
    section(4, &verse, 0.0);
    section(12, &verse, 0.7);
    section(20, &chorus, 1.0);
    section(28, &[D, BM, G, A4], 0.8);
    section(32, &verse, 0.8);
    section(40, &[G, G, A4, A], 0.6);
    section(44, &chorus, 1.0);
    section(52, &[G, G, BM, BM, D, D], 0.0);
    for (bar, (pad, bass), drums) in plan {
        let chorus = (20..28).contains(&bar) || (44..52).contains(&bar);
        s.pad(bar, 1.0, pad, if chorus { 0.062 } else { 0.05 });
        let figure: &[usize] = if chorus { &[0, 2, 3, 4, 3, 2, 1, 2] } else { &[0, 1, 2, 3, 2, 1] };
        s.broken(Voice::Keys, bar, pad, figure, if chorus { 0.085 } else { 0.07 });
        s.add(Voice::Bass, bar, 0.0, 2.3, bass, 0.26, 0.0);
        s.add(Voice::Bass, bar, 2.5, 1.3, if chorus { bass + 12 } else { bass }, 0.14, 0.0);
        if drums > 0.0 {
            s.soft_drums(bar, drums);
        }
    }
    s.pad(58, 1.5, D.0, 0.06);
    s.add(Voice::Bass, 58, 0.0, 6.0, 38, 0.2, 0.0);
    for (i, key) in [66, 69, 74, 78].into_iter().enumerate() {
        s.add(Voice::Bell, 58, i as f64, 2.0, key, 0.05, 0.3);
    }

    let lines = words(1);
    for (line, melody) in lines.lines.iter().zip(RADIO_MELODY) {
        for (word, key) in line.words.iter().zip(melody) {
            sing(&mut s, border, word, *key, 0.17);
        }
    }
    s
}

/// The lyrics are the score of the melody: one tone for each word, at the time of the word.
fn sing(s: &mut Score, song_start: f64, word: &melofy_api::LyricWord, key: i32, gain: f32) {
    let start = song_start + word.start.as_secs_f64();
    let length = (word.end - word.start).as_secs_f64();
    s.notes.push(super::score::Note {
        voice: Voice::Lead,
        start,
        // A little shorter, so that words with the same tone stay apart.
        length: (length - 0.12).max(length * 0.5),
        pitch: super::score::hertz(key),
        gain,
        side: 0.0,
    });
}

fn words(made: usize) -> std::sync::Arc<Lyrics> {
    // Embedded in the program and covered by tests; without them the song has no melody.
    verses::lyrics(MADE[made].song).unwrap_or_else(|| Lyrics { timing: melofy_api::Timing::None, lines: vec![] }.into())
}

/// Sings a whole text with an invented melody. `chord_at` gives the chord for a time in seconds.
fn sing_all(s: &mut Score, made: usize, scale: &[i32], gain: f32, chord_at: impl Fn(f64) -> Chord) {
    let mut singer = Singer::new(scale, 11);
    for line in &words(made).lines {
        for (i, word) in line.words.iter().enumerate() {
            let on_beat = (word.start.as_secs_f64() / s.beat).fract() < 0.02;
            let chord = chord_at(word.start.as_secs_f64());
            let key = singer.next(chord.0, on_beat || i + 1 == line.words.len());
            sing(s, 0.0, word, key, gain);
        }
    }
}

/// Slow, without drums: a ferry with its engine and its horn.
fn ferry_in_fog() -> Score {
    let mut s = Score::new(0.0, 1.0, 4.0, Bed { gain: 0.75, bright: 0.05, swell: 11.3 });
    let chords = [BM, G, EM, FSM];
    for i in 0..10 {
        let (pad, bass) = chords[i as usize % 4];
        s.pad(i * 2, 2.0, pad, 0.065);
        s.add(Voice::Bass, i * 2, 0.0, 7.0, bass, 0.15, 0.0);
    }
    for bar in 0..20 {
        for i in 0..8 {
            s.add(Voice::Kick, bar, f64::from(i) * 0.5, 0.3, 30, 0.09, -0.2);
        }
    }
    for bar in [1, 8, 15] {
        s.add(Voice::Horn, bar, 0.0, 3.0, 35, 0.1, 0.4);
        s.add(Voice::Horn, bar, 0.0, 3.0, 42, 0.05, 0.4);
    }
    let melody = [
        (3, 0.0, 78),
        (3, 1.5, 76),
        (3, 3.0, 74),
        (5, 0.0, 71),
        (5, 2.0, 74),
        (6, 1.0, 69),
        (9, 0.0, 78),
        (9, 1.5, 81),
        (9, 3.0, 78),
        (11, 0.0, 76),
        (11, 2.0, 74),
        (12, 1.0, 71),
        (16, 0.0, 74),
        (17, 0.0, 71),
        (18, 0.0, 66),
    ];
    for (bar, beat, key) in melody {
        s.add(Voice::Keys, bar, beat, 3.0, key, 0.14, 0.2);
        s.add(Voice::Bell, bar, beat + 0.5, 2.0, key - 12, 0.03, -0.4);
    }
    s
}

/// Faster and nervous; in the middle only a beacon is left.
fn signal_loss() -> Score {
    const E9: Chord = (&[55, 59, 64, 66], 40);
    const C7: Chord = (&[55, 60, 64, 71], 36);
    const G6: Chord = (&[55, 62, 64, 71], 43);
    const D9: Chord = (&[54, 57, 62, 64], 38);
    let chords = [E9, C7, G6, D9];
    let mut s = Score::new(0.0, 0.75, 4.0, Bed { gain: 0.045, bright: 0.6, swell: 6.0 });
    let chord_at = move |bar: i32| chords[bar as usize % 4];
    for bar in 0..35 {
        let (pad, bass) = chord_at(bar);
        let alone = (16..20).contains(&bar);
        s.pad(bar, 1.0, pad, if alone { 0.03 } else { 0.05 });
        if alone {
            // The word "tide" in Morse code: - .. -.. .
            let beacon: &[(f64, f64)] =
                [&[(0.0, 0.6)][..], &[(0.0, 0.2), (0.5, 0.2)], &[(0.0, 0.6), (1.0, 0.2), (1.5, 0.2)], &[(0.0, 0.2)]]
                    [bar as usize - 16];
            for (beat, beats) in beacon {
                s.add(Voice::Lead, bar, *beat, *beats, 83, 0.035, 0.5);
            }
            continue;
        }
        if bar < 34 {
            s.broken(Voice::Keys, bar, pad, &[0, 2, 1, 3, 4, 3, 1, 2], 0.075);
        }
        if (4..32).contains(&bar) {
            for beat in [0.0, 1.5, 2.5] {
                s.add(Voice::Bass, bar, beat, 0.9, bass, 0.22, 0.0);
            }
            s.soft_drums(bar, 0.9);
        }
    }
    sing_all(&mut s, 3, &[59, 62, 64, 66, 67, 69, 71, 74], 0.15, |t| chord_at((t / 3.0) as i32));
    s
}

/// A slow waltz.
fn lamplight() -> Score {
    const G9: Chord = (&[55, 59, 62, 69], 43);
    const E7: Chord = (&[55, 59, 62, 64], 40);
    const C9: Chord = (&[55, 60, 62, 64], 36);
    const D4: Chord = (&[57, 62, 64, 67], 38);
    let chords = [G9, E7, C9, D4];
    let mut s = Score::new(0.0, 1.0, 3.0, Bed { gain: 0.4, bright: 0.06, swell: 12.0 });
    let chord_at = move |bar: i32| if bar >= 37 { G9 } else { chords[((bar + 1) / 2) as usize % 4] };
    for bar in 0..38 {
        let (pad, bass) = chord_at(bar);
        s.pad(bar, 1.0, pad, 0.05);
        s.add(Voice::Bass, bar, 0.0, 2.2, bass, 0.22, 0.0);
        for (beat, tones) in [(1.0, [1, 2]), (2.0, [2, 3])] {
            for tone in tones {
                s.add(Voice::Keys, bar, beat, 1.2, pad[tone], 0.06, 0.3);
            }
        }
        if (9..35).contains(&bar) {
            s.add(Voice::Brush, bar, 1.0, 0.4, 60, 0.05, 0.1);
            s.add(Voice::Brush, bar, 2.0, 0.4, 60, 0.07, 0.1);
        }
        if bar % 4 == 2 {
            s.add(Voice::Bell, bar, 1.5, 2.0, pad[3] + 12, 0.035, -0.5);
        }
    }
    sing_all(&mut s, 4, &[59, 62, 64, 67, 69, 71, 74], 0.15, |t| chord_at((t / 3.0) as i32));
    s
}

/// Bells in a round, like lanterns swinging.
fn paper_lanterns() -> Score {
    const F: Chord = (&[57, 60, 65, 67], 41);
    const C: Chord = (&[55, 60, 64, 67], 36);
    const AM: Chord = (&[57, 60, 64, 67], 45);
    const G4: Chord = (&[55, 60, 62, 67], 43);
    let mut s = Score::new(0.0, 60.0 / 90.0, 4.0, Bed { gain: 0.12, bright: 0.12, swell: 8.0 });
    for bar in 0..22 {
        let (pad, bass) = [F, C, AM, G4][bar as usize % 4];
        s.pad(bar, 1.0, pad, 0.05);
        s.broken(Voice::Bell, bar, pad, &[4, 2, 5, 3, 6, 3, 5, 2], 0.045);
        if bar >= 4 {
            s.add(Voice::Bass, bar, 0.0, 1.8, bass, 0.22, 0.0);
            s.add(Voice::Bass, bar, 2.0, 1.6, bass + 7, 0.13, 0.0);
        }
        if (8..20).contains(&bar) {
            s.soft_drums(bar, 0.7);
        }
    }
    let tune = [
        (0.0, 1.5, 72),
        (1.5, 0.5, 74),
        (2.0, 2.0, 76),
        (4.0, 1.5, 79),
        (5.5, 0.5, 76),
        (6.0, 2.0, 74),
        (8.0, 1.5, 72),
        (9.5, 0.5, 74),
        (10.0, 1.0, 76),
        (11.0, 1.0, 72),
        (12.0, 3.0, 69),
    ];
    for bar in [4, 8, 16] {
        for (beat, beats, key) in tune {
            s.add(Voice::Lead, bar, beat, beats * 0.9, key - 12, 0.13, 0.1);
        }
    }
    s.pad(22, 1.0, C.0, 0.05);
    s
}

fn tin_roof() -> Score {
    const AM: Chord = (&[57, 60, 64, 71], 45);
    const F: Chord = (&[57, 60, 64, 65], 41);
    const C: Chord = (&[55, 60, 64, 67], 36);
    const G4: Chord = (&[55, 60, 62, 67], 43);
    let mut s = Score::new(0.0, 60.0 / 96.0, 4.0, Bed { gain: 0.03, bright: 0.5, swell: 14.0 });
    let mut rng = Rng::new(96);
    // Rain: thin at first, then dense, then thin again.
    for i in 0..620 {
        let t = (i as f64 + f64::from(rng.unit())) / 620.0;
        if f64::from(rng.unit()) < 0.25 + (t * std::f64::consts::PI).sin() {
            let key = rng.pick(&[88, 91, 93, 96, 98, 100, 103]);
            s.add(Voice::Drop, 0, t * 90.0, 0.1, key, rng.range(0.008, 0.035), rng.range(-0.9, 0.9));
        }
    }
    for bar in 0..22 {
        let (pad, bass) = [AM, F, C, G4][bar as usize % 4];
        s.pad(bar, 1.0, pad, 0.05);
        if bar >= 2 {
            s.broken(Voice::Keys, bar, pad, &[0, 3, 2, 4, 1, 3, 2, 5], 0.095);
        }
        if bar >= 6 {
            s.add(Voice::Bass, bar, 0.0, 1.4, bass, 0.23, 0.0);
            s.add(Voice::Bass, bar, 2.5, 1.2, bass, 0.15, 0.0);
        }
        if (6..20).contains(&bar) {
            s.soft_drums(bar, 0.75);
        }
    }
    let mut singer = Singer::new(&[57, 60, 62, 64, 67, 69, 72], 3);
    for bar in (8..20).filter(|b| b % 4 != 3) {
        let chord = [AM, F, C, G4][bar as usize % 4].0;
        for (beat, beats) in [(0.0, 1.4), (1.5, 0.9), (2.5, 1.3)] {
            let key = singer.next(chord, beat == 0.0);
            s.add(Voice::Lead, bar, beat, beats * 0.9, key, 0.12, -0.1);
        }
    }
    s
}

fn thread_and_candle() -> Score {
    const F: Chord = (&[57, 60, 65, 67], 41);
    const DM: Chord = (&[57, 60, 62, 65], 38);
    const BB: Chord = (&[58, 62, 65, 69], 46);
    const C: Chord = (&[55, 60, 64, 67], 36);
    let mut s = Score::new(0.0, 60.0 / 90.0, 3.0, Bed { gain: 0.1, bright: 0.1, swell: 10.0 });
    let chord_at = |bar: i32| [F, DM, BB, C][bar as usize / 2 % 4];
    for bar in 0..30 {
        let (pad, bass) = if bar >= 28 { F } else { chord_at(bar) };
        s.pad(bar, 1.0, pad, 0.055);
        s.broken(Voice::Keys, bar, pad, &[0, 2, 3, 4, 3, 2], 0.08);
        if bar >= 4 {
            s.add(Voice::Bass, bar, 0.0, 2.4, bass, 0.2, 0.0);
        }
        if bar % 8 == 7 {
            s.add(Voice::Bell, bar, 1.0, 2.0, pad[3] + 12, 0.04, 0.4);
        }
    }
    let mut singer = Singer::new(&[57, 60, 62, 65, 67, 69, 72], 21);
    for bar in (4..28).filter(|b| b % 4 != 3) {
        for (beat, beats) in if bar % 2 == 0 { [(0.0, 1.8), (2.0, 0.9)] } else { [(0.0, 0.9), (1.0, 1.8)] } {
            let key = singer.next(chord_at(bar).0, beat == 0.0);
            s.add(Voice::Lead, bar, beat, beats * 0.92, key, 0.12, 0.0);
        }
    }
    s
}
