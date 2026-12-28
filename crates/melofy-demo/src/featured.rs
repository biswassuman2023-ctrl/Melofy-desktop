//! The first albums of the library, in "recently added" order: the twelve from the concept
//! picture, then samples of every script and of extreme lengths, where a reviewer sees them.

use crate::cover::palette::{LOW_TIDE, Palette};
use crate::titles::Tongue;

pub struct Featured {
    pub title: &'static str,
    pub artist: &'static str,
    pub year: u16,
    pub tongue: Tongue,
    /// Cover family, palette and spine, where the concept picture fixes them.
    pub look: Option<(u8, Palette, u32)>,
    pub songs: u16,
    /// Names of the first songs; the rest is generated.
    pub titles: &'static [&'static str],
}

const fn concept(
    title: &'static str,
    artist: &'static str,
    year: u16,
    spine: u32,
    family: u8,
    palette: [u32; 5],
    songs: u16,
) -> Featured {
    let look = Some((family, Palette::from_hex(palette), spine));
    Featured { title, artist, year, tongue: Tongue::English, look, songs, titles: &[] }
}

const fn sample(title: &'static str, artist: &'static str, year: u16, tongue: Tongue, songs: u16) -> Featured {
    Featured { title, artist, year, tongue, look: None, songs, titles: &[] }
}

const fn named(album: Featured, titles: &'static [&'static str]) -> Featured {
    Featured { titles, ..album }
}

use Tongue::*;

pub const FEATURED: &[Featured] = &[
    named(
        concept(
            "Paper Lanterns",
            "Ines Marrow",
            2026,
            0x8A3F22,
            0,
            [0x3A1710, 0xE0843F, 0x8A3F22, 0xF4C66A, 0xF6E4C8],
            8,
        ),
        &[
            "Paper Lanterns",
            "Tin Roof, First Rain",
            "Thread and Candle",
            "The Bridge Is Mostly Light",
            "Small Hours, Small Boats",
            "What the Wick Remembers",
            "Festival of One",
            "Carry It Home",
        ],
    ),
    named(
        Featured {
            title: "Low Tide Radio",
            artist: "Harbour Static",
            year: 2025,
            tongue: English,
            look: Some((1, LOW_TIDE, 0x0F4C5C)),
            songs: 5,
            titles: &[],
        },
        &["Breakwater", "Low Tide Radio", "Ferry in Fog", "Signal Loss", "Lamplight on Wet Sand"],
    ),
    concept("Glass Elevator", "Nine Floors", 2025, 0x1F5A58, 2, [0xDCEBE4, 0x1F5A58, 0x7FC4B8, 0xF0B35A, 0x12302F], 11),
    concept(
        "Letters to a Weather Station in the North",
        "Oda Fell",
        2024,
        0x39427E,
        3,
        [0xE8E6F2, 0x39427E, 0x9AA7E0, 0xF08A6B, 0x1D2145],
        9,
    ),
    concept(
        "Sugar & Voltage",
        "Mina Park Trio",
        2024,
        0x9C2447,
        4,
        [0x9C2447, 0xFFE3DC, 0xFF7A90, 0xFFC857, 0x3B0B1C],
        10,
    ),
    concept("Half-Lit Rooms", "Calder", 2023, 0x6D5417, 5, [0x2A2010, 0xD9B65A, 0x6D5417, 0xF6E3A8, 0xF7EED6], 12),
    concept(
        "The Long Way to Quiet",
        "Ansa Virtanen",
        2023,
        0x2F5A36,
        6,
        [0xEDF0DC, 0x2F5A36, 0x9CC48A, 0xE8A24E, 0x182F1D],
        7,
    ),
    concept(
        "Night Bus, Window Seat",
        "Tomas Reyl",
        2022,
        0x5F2F77,
        7,
        [0x5F2F77, 0xC58AE0, 0x3E1D52, 0xFFC76B, 0xF6E8FA],
        11,
    ),
    concept("Salt", "Ferro & Lune", 2021, 0xE6D2D6, 8, [0xE6D2D6, 0xF8F0EE, 0xC9A7AF, 0x7F5B66, 0x4A2F39], 6),
    concept(
        "Every Bright Machine",
        "Kilohertz Choir",
        2020,
        0xA34A22,
        9,
        [0xF3E2CC, 0xA34A22, 0xF0A070, 0x2F6F73, 0x3A1A10],
        13,
    ),
    concept("Undertow Songs", "Maré", 2019, 0x1C587C, 10, [0x1C587C, 0x6FB3D8, 0x123A54, 0xF2D9A6, 0xEAF4F8], 10),
    concept(
        "Orchard, Midnight",
        "Willa Thorne",
        2018,
        0x5D5C18,
        11,
        [0x23260F, 0xC9C764, 0x5D5C18, 0xE58B4A, 0xF3F0CF],
        9,
    ),
    // Scripts and lengths.
    sample("बारिश की चिट्ठी", "नदी मंडली", 2024, Hindi, 9),
    sample(
        "The Complete and Slightly Unreliable History of Every Lighthouse Keeper Who Ever Learned to Play the Accordion",
        "The Northern Lighthouse Keepers’ Accordion and Harmonium Society Orchestra",
        2016,
        English,
        18,
    ),
    sample("雨の手紙", "灯台の楽団", 2022, Japanese, 10),
    sample("Tiny Weather 🌦️", "Two Umbrellas", 2025, English, 8),
    sample("صوت البحر", "فرقة الريح", 2015, Arabic, 7),
    sample("바다의 편지", "구름 악단", 2023, Korean, 10),
    sample(
        "An Incomplete Map of the Rooms We Rented, the Trains We Missed and the People Who Waited Anyway",
        "Rosalind Harkavy",
        2021,
        English,
        14,
    ),
    sample("নদীর গান", "মেঘ আসর", 2012, Bengali, 8),
    sample("மழையின் பாடல்", "கடல் இசைக்குழு", 2018, Tamil, 9),
    // One letter, one unbreakable word, one song, and more songs than fit on a screen.
    sample("É", "Odile Corvane", 2009, English, 4),
    sample("Nachtzugschlafwagenschaffnermützenknopf", "Wendela Birkholt", 2003, English, 9),
    sample("One Evening, Unedited", "Quillane Duo", 1998, English, 1),
    sample("Field Recordings from the Estuary, Volumes 1 to 12", "Emeka Saltmarsh", 2011, English, 96),
    // Several directions of writing in one title.
    sample("海 / Sea / البحر / समुद्र", "Driftwood Collective", 2020, English, 6),
    sample("真夜中のフェリー (Midnight Ferry)", "海の三重奏団", 2017, Japanese, 9),
    sample("🌊🌊🌊", "Saoirse and the Whales", 2024, English, 5),
    sample("रात और नदी", "बादल टोली", 2008, Hindi, 8),
    sample("رسالة الليل", "رباعي القمر", 2019, Arabic, 6),
];
