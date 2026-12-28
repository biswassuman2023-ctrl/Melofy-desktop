//! Forty playlists, among them an empty one, a very long one and names in several scripts.

use std::sync::Arc;

use melofy_api::SongId;

use crate::rng::Rng;
use crate::songs;

pub struct List {
    pub title: &'static str,
    pub songs: Arc<[SongId]>,
}

/// The first one holds exactly the songs that can be heard.
const TITLES: [&str; 40] = [
    "Songs you can hear",
    "Night drive",
    "Sunday, slowly",
    "Kitchen radio",
    "Rain on the skylight",
    "For the train home",
    "रात की सैर",
    "Headphones only",
    "Cleaning the flat, loudly",
    "New playlist",
    "Everything with an accordion",
    "Letters and lamps",
    "বৃষ্টির দিন",
    "Working late",
    "Long walks",
    "The very long list of songs to play when friends stay for one more cup of tea and nobody wants to go home",
    "夜の散歩",
    "Harbour evenings",
    "Loud and short",
    "Quiet and long",
    "موسيقى المساء",
    "Borrowed from Maren",
    "Sing-alongs",
    "Instrumental",
    "மாலை நேரம்",
    "Before breakfast",
    "Winter coats",
    "비 오는 날",
    "Bus window",
    "One hit each",
    "Slow dancing",
    "Summer 2024 ☀️",
    "Tape side A",
    "Tape side B",
    "To sort",
    "Sleep",
    "Running",
    "Old favourites",
    "Just one song",
    "The big one",
];

pub fn make(songs_in_library: usize, rng: &mut Rng) -> Vec<List> {
    let lists = TITLES.iter().map(|&title| {
        let count = match title {
            "Songs you can hear" => return List { title, songs: songs::MADE.iter().map(|m| m.song).collect() },
            "New playlist" => 0,
            "Just one song" => 1,
            "The big one" => 2_500,
            _ => rng.between(9, 120),
        };
        let songs = (0..count).map(|_| SongId(rng.below(songs_in_library) as u32)).collect();
        List { title, songs }
    });
    lists.collect()
}
