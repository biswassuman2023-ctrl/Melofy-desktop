//! Checks the rules of docs/DESIGN.md against the descriptions of the window themselves.

use std::path::Path;

use slint::Color;

use crate::backdrop::{self, contrast};
use crate::collection::plate;

fn sources() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".slint") {
            files.push((name, std::fs::read_to_string(entry.path()).unwrap()));
        }
    }
    assert!(files.len() > 10);
    files
}

fn colour(text: &str) -> Color {
    let part = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    Color::from_rgb_u8(part(0), part(2), part(4))
}

/// The value of `name` behind `start`, for example the ink of the light tones.
fn token(start: &str, name: &str) -> Color {
    let (_, tokens) = sources().into_iter().find(|(file, _)| file == "tokens.slint").unwrap();
    let block = &tokens[tokens.find(start).unwrap()..];
    let value = &block[block.find(&format!(" {name}: #")).unwrap_or_else(|| panic!("{start} {name}"))..];
    colour(&value[value.find('#').unwrap() + 1..])
}

#[test]
fn colours_and_sizes_come_from_the_tokens() {
    let mut wrong = Vec::new();
    for (file, text) in sources() {
        if file == "tokens.slint" {
            continue;
        }
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            let literal = |start: &str, fits: fn(char) -> bool| {
                code.match_indices(start).any(|(at, _)| code[at + start.len()..].starts_with(fits))
            };
            if literal("#", |c| c.is_ascii_hexdigit()) || literal("font-size: ", |c| c.is_ascii_digit()) {
                wrong.push(format!("{file}:{}: {}", number + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A colour with its strength, as it is written in the tokens.
fn strength(start: &str, name: &str) -> f32 {
    let (_, tokens) = sources().into_iter().find(|(file, _)| file == "tokens.slint").unwrap();
    let block = &tokens[tokens.find(start).unwrap()..];
    let value = &block[block.find(&format!(" {name}: #")).unwrap()..];
    let value = &value[value.find('#').unwrap() + 1..];
    let end = value.find(|c: char| !c.is_ascii_hexdigit()).unwrap();
    if end == 8 { u8::from_str_radix(&value[6..8], 16).unwrap() as f32 / 255.0 } else { 1.0 }
}

#[test]
fn text_can_be_read_in_both_appearances() {
    for tones in ["night: {", "day: {"] {
        for ink in ["ink", "muted"] {
            let found = contrast(token(tones, "pop"), token(tones, ink));
            assert!(found >= 4.5, "{tones} {ink} in menus: {found:.2}");
        }
        let chosen = contrast(token(tones, "primary"), token(tones, "on-primary"));
        assert!(chosen >= 4.5, "{tones} {chosen:.2}");
    }
}

/// The backdrop is kept light or dark enough for the glass that is described in the tokens. What
/// it reaches with the quiet text is tested there.
#[test]
fn the_backdrop_knows_the_glass() {
    for (tones, name, (glass, strong)) in
        [("day: {", "glass-bottom", backdrop::GLASS_DAY), ("night: {", "glass-top", backdrop::GLASS_NIGHT)]
    {
        let written = token(tones, name);
        assert_eq!([written.red(), written.green(), written.blue()].map(f32::from), glass, "{tones}");
        assert!((strength(tones, name) - strong).abs() < 0.005, "{tones}");
    }
}

#[test]
fn letters_on_any_colour_can_be_read() {
    for step in 0..4096_u32 {
        let part = |shift: u32| ((step >> shift & 15) * 17) as u8;
        let (fill, ink) = plate(Some(&melofy_api::Rgb(part(0), part(4), part(8))));
        let found = contrast(fill, ink);
        assert!(found >= 4.5, "{fill:?}: {found:.2}");
    }
}
