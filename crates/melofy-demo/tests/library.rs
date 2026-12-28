//! What the window relies on.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use melofy_api::{AlbumId, ArtistId, Library, PlaylistId, SongId, Sort, Timing};
use melofy_demo::{ALBUMS, ARTISTS, DemoLibrary, PLAYLISTS, SONGS, lyrics};

const SORTS: [Sort; 4] = [Sort::RecentlyAdded, Sort::Title, Sort::Artist, Sort::Year];

#[test]
fn has_the_promised_size_and_consistent_ids() {
    let library = DemoLibrary::new(None);
    assert_eq!((SONGS, ALBUMS, ARTISTS, PLAYLISTS), (50_000, 4_000, 1_500, 40));
    let mut songs = 0;
    for i in 0..ALBUMS as u32 {
        let album = library.album(AlbumId(i)).unwrap();
        let ids = library.album_songs(AlbumId(i));
        assert_eq!(ids.len(), album.songs as usize);
        assert!(!ids.is_empty() && !album.title.trim().is_empty() && !album.artist.trim().is_empty());
        for (track, id) in ids.iter().enumerate() {
            assert_eq!(id.0, songs);
            let song = library.song(*id).unwrap();
            assert_eq!((song.album, usize::from(song.track)), (AlbumId(i), track + 1));
            assert_eq!((&song.artist, &song.album_title), (&album.artist, &album.title));
            assert!(!song.title.trim().is_empty() && song.length > Duration::from_secs(20) && !song.playable);
            songs += 1;
        }
        assert!(library.artist_albums(album.artist_id).contains(&AlbumId(i)));
    }
    assert_eq!(songs as usize, SONGS);
    let of_artists: u32 = library.artists("").iter().map(|a| library.artist(*a).unwrap().albums).sum();
    assert_eq!(of_artists as usize, ALBUMS);
    let names: HashSet<_> = library.artists("").iter().map(|a| library.artist(*a).unwrap().name).collect();
    assert_eq!(names.len(), ARTISTS);
}

#[test]
fn unknown_ids_are_harmless() {
    let library = DemoLibrary::new(None);
    for id in [SONGS as u32, u32::MAX] {
        assert!(library.song(SongId(id)).is_none() && library.file(SongId(id)).is_none());
        assert!(library.album(AlbumId(id)).is_none() && library.cover(AlbumId(id), 10).is_none());
        assert!(library.artist(ArtistId(id)).is_none() && library.playlist(PlaylistId(id)).is_none());
        assert!(library.album_songs(AlbumId(id)).is_empty() && library.artist_albums(ArtistId(id)).is_empty());
        assert!(library.playlist_songs(PlaylistId(id)).is_empty() && library.lyrics(SongId(id)).is_none());
    }
}

#[test]
fn is_the_same_every_time() {
    let (a, b) = (DemoLibrary::new(None), DemoLibrary::new(None));
    for i in (0..SONGS as u32).step_by(97) {
        let (a, b) = (a.song(SongId(i)).unwrap(), b.song(SongId(i)).unwrap());
        assert_eq!((a.title, a.artist, a.length), (b.title, b.artist, b.length));
    }
}

#[test]
fn starts_like_the_concept_picture() {
    let library = DemoLibrary::new(None);
    let expected = [
        ("Paper Lanterns", "Ines Marrow", 2026, 0x8A3F22),
        ("Low Tide Radio", "Harbour Static", 2025, 0x0F4C5C),
        ("Glass Elevator", "Nine Floors", 2025, 0x1F5A58),
        ("Letters to a Weather Station in the North", "Oda Fell", 2024, 0x39427E),
        ("Sugar & Voltage", "Mina Park Trio", 2024, 0x9C2447),
        ("Half-Lit Rooms", "Calder", 2023, 0x6D5417),
        ("The Long Way to Quiet", "Ansa Virtanen", 2023, 0x2F5A36),
        ("Night Bus, Window Seat", "Tomas Reyl", 2022, 0x5F2F77),
        ("Salt", "Ferro & Lune", 2021, 0xE6D2D6),
        ("Every Bright Machine", "Kilohertz Choir", 2020, 0xA34A22),
        ("Undertow Songs", "Maré", 2019, 0x1C587C),
        ("Orchard, Midnight", "Willa Thorne", 2018, 0x5D5C18),
    ];
    for (id, (title, artist, year, spine)) in library.albums("", Sort::RecentlyAdded).iter().zip(expected) {
        let album = library.album(*id).unwrap();
        let colour = u32::from_be_bytes([0, album.spine.0, album.spine.1, album.spine.2]);
        assert_eq!((&*album.title, &*album.artist, album.year, colour), (title, artist, year, spine));
    }
    let titles: Vec<_> = library.album_songs(AlbumId(1)).iter().map(|s| library.song(*s).unwrap().title).collect();
    let expected = ["Breakwater", "Low Tide Radio", "Ferry in Fog", "Signal Loss", "Lamplight on Wet Sand"];
    assert!(titles.iter().map(|t| &**t).eq(expected));
}

#[test]
fn has_long_titles_and_every_script() {
    let library = DemoLibrary::new(None);
    let titles: Vec<_> = (0..SONGS as u32).map(|i| library.song(SongId(i)).unwrap().title).collect();
    let long = titles.iter().filter(|t| t.chars().count() > 90).count();
    assert!((300..2_500).contains(&long), "{long} long titles");
    let blocks = [
        ("Hindi", '\u{900}'..='\u{97f}'),
        ("Bengali", '\u{980}'..='\u{9ff}'),
        ("Tamil", '\u{b80}'..='\u{bff}'),
        ("Arabic", '\u{600}'..='\u{6ff}'),
        ("Japanese", '\u{3040}'..='\u{30ff}'),
        ("Korean", '\u{ac00}'..='\u{d7a3}'),
        ("Emoji", '\u{1f300}'..='\u{1faff}'),
    ];
    for (name, block) in blocks {
        let songs = titles.iter().filter(|t| t.chars().any(|c| block.contains(&c))).count();
        assert!(songs > 60, "{name}: {songs} songs");
        let shown = library
            .albums("", Sort::RecentlyAdded)
            .iter()
            .take(30)
            .any(|id| library.album(*id).unwrap().title.chars().any(|c| block.contains(&c)));
        assert!(shown, "{name} among the first albums");
    }
    let different: HashSet<_> = titles.iter().collect();
    assert!(different.len() > SONGS / 2, "only {} different titles", different.len());
}

/// WCAG 2, written again here so that the check does not depend on the code it checks.
#[test]
fn all_spines_are_readable() {
    let library = DemoLibrary::new(None);
    let luminance = |c: melofy_api::Rgb| {
        let part = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(c.0) + 0.7152 * part(c.1) + 0.0722 * part(c.2)
    };
    let (mut lowest, mut dark_text, mut colours) = (f64::MAX, 0, HashSet::new());
    for id in library.albums("", Sort::RecentlyAdded).iter() {
        let album = library.album(*id).unwrap();
        let (back, text) = (luminance(album.spine), luminance(album.on_spine));
        lowest = lowest.min((back.max(text) + 0.05) / (back.min(text) + 0.05));
        dark_text += u32::from(text < back);
        colours.insert((album.spine.0, album.spine.1, album.spine.2));
        let allowed = [melofy_api::Rgb(0xFF, 0xF0, 0xF6), melofy_api::Rgb(0x27, 0x0D, 0x20)];
        assert!(allowed.contains(&album.on_spine));
    }
    println!("lowest contrast {lowest:.2}, {dark_text} pale spines, {} colours", colours.len());
    assert!(lowest >= 4.5, "{lowest}");
    assert!(colours.len() > 1_000);
}

/// Compares the fast search with the obvious one.
#[test]
fn filters_like_a_plain_search() {
    let library = DemoLibrary::new(None);
    for filter in ["RADIO", "the kettle", "e", "रात", "雨", "밤의", "البحر", "மழை", "🌊", "no such song"]
    {
        let words: Vec<String> = filter.to_lowercase().split(' ').map(String::from).collect();
        let hit = |title: &str, artist: &str| {
            let (title, artist) = (title.to_lowercase(), artist.to_lowercase());
            words.iter().all(|w| title.contains(w) || artist.contains(w))
        };
        for sort in [Sort::RecentlyAdded, Sort::Title] {
            let slow = |id: &&SongId| library.song(**id).is_some_and(|s| hit(&s.title, &s.artist));
            let expected: Vec<SongId> = library.songs("", sort).iter().filter(slow).copied().collect();
            let found = library.songs(filter, sort);
            // The library also finds letters without their accents, so it may find more.
            assert!(expected.iter().all(|id| found.contains(id)) && found.len() < expected.len() + 80, "{filter}");
        }
        assert_eq!(library.songs(filter, Sort::Title).is_empty(), filter == "no such song", "{filter}");
    }
    let albums = library.albums("mare", Sort::RecentlyAdded);
    assert!(albums.contains(&AlbumId(10)));
    assert_eq!(library.artists("harbour static").len(), 1);
    assert_eq!(library.playlists("NIGHT DRIVE").len(), 1);
    assert_eq!(library.playlists("").len(), PLAYLISTS);
}

#[test]
fn sort_orders_hold_every_entry_once() {
    let library = DemoLibrary::new(None);
    for sort in SORTS {
        assert_eq!(library.songs("", sort).iter().collect::<HashSet<_>>().len(), SONGS);
        assert_eq!(library.albums("", sort).iter().collect::<HashSet<_>>().len(), ALBUMS);
    }
    let years: Vec<u16> = library.albums("", Sort::Year).iter().map(|a| library.album(*a).unwrap().year).collect();
    assert!(years.is_sorted_by(|a, b| a >= b));
}

#[test]
fn playlists_have_bands_and_songs() {
    let library = DemoLibrary::new(None);
    for id in library.playlists("").iter() {
        let list = library.playlist(*id).unwrap();
        assert_eq!(library.playlist_songs(*id).len(), list.songs as usize);
        assert!(list.bands.len() <= 4 && list.bands.is_empty() == (list.songs == 0));
    }
}

#[test]
fn lyrics_of_the_album_have_the_promised_timing() {
    let library = DemoLibrary::new(None);
    let of = |song: u32| library.lyrics(SongId(song));
    assert_eq!(of(8).unwrap().timing, Timing::Line);
    assert!(of(10).is_none());
    assert_eq!(of(0).unwrap().timing, Timing::None);
    for song in [9, 11, 12] {
        let (lyrics, length) = (of(song).unwrap(), library.song(SongId(song)).unwrap().length);
        assert_eq!(lyrics.timing, Timing::Word);
        for pair in lyrics.lines.windows(2) {
            assert!(pair[0].end <= pair[1].start);
        }
        for line in &lyrics.lines {
            assert!(line.start < line.end && line.end < length);
            assert_eq!(line.words.iter().map(|w| w.text.as_str()).collect::<String>(), line.text);
            assert!(line.words.iter().all(|w| w.start < w.end));
        }
    }
    assert!(of(11).unwrap().lines.iter().any(|l| l.text.chars().count() > 140));

    // The moment of the concept picture.
    let radio = of(9).unwrap();
    let line = radio.lines.iter().find(|l| l.text == "and the radio hums what the water won’t say").unwrap();
    let now = Duration::from_secs(80);
    let sung: String = line.words.iter().filter(|w| w.end <= now).map(|w| w.text.as_str()).collect();
    assert_eq!(sung, "and the radio hums ");
    assert!(line.words.iter().skip(4).all(|w| w.start > now));
}

#[test]
fn reads_common_and_odd_lrc() {
    let text = "\u{feff}[ti:x]\r\n[offset:+500]\r\n[00:10.5]one\r\n[00:20:25][01:00.250] two  \r\n[00:15.00]\r\n[Chorus]\r\nstray\r\n[9:99.1]bad\r\n[02:00]<02:00.00>a <02:01.00><02:01.50>b <02:02,00>c";
    let lyrics = lyrics::parse(text.as_bytes()).unwrap();
    let ms = |d: Duration| d.as_millis();
    let lines: Vec<_> = lyrics.lines.iter().map(|l| (ms(l.start), ms(l.end), l.text.as_str())).collect();
    assert_eq!(lines[0], (10_000, 14_500, "one"));
    assert_eq!(lines[1], (19_750, 59_750, "two"));
    assert_eq!(lines[2], (59_750, 119_500, "two"));
    let words: Vec<_> = lyrics.lines[3].words.iter().map(|w| (ms(w.start), ms(w.end), w.text.as_str())).collect();
    assert_eq!(words, [(119_500, 120_500, "a "), (121_000, 121_500, "b "), (121_500, 122_500, "c")]);
    assert_eq!(lyrics.timing, Timing::Word);

    let plain = lyrics::parse(b"\n[Chorus]\nla la\n\nla\n").unwrap();
    assert_eq!((plain.timing, plain.lines.len()), (Timing::None, 4));
    for nothing in ["", "\n\n", "[ti:x]", "[00:01.00]", "\u{feff}"] {
        assert!(lyrics::parse(nothing.as_bytes()).is_none(), "{nothing:?}");
    }
    assert!(lyrics::parse(&vec![b'a'; lyrics::MAX_BYTES + 1]).is_none());
}

/// Holds for any input.
fn check(lyrics: &melofy_api::Lyrics) {
    assert!(lyrics.lines.len() <= lyrics::MAX_LINES);
    let mut before = Duration::ZERO;
    for line in &lyrics.lines {
        assert!(line.start >= before && line.end >= line.start);
        assert!(line.text.chars().count() <= lyrics::MAX_LINE_CHARS);
        before = line.start;
        let mut now = line.start;
        for word in &line.words {
            assert!(word.start >= now && word.end >= word.start && word.end <= line.end);
            now = word.end;
        }
    }
}

#[test]
fn survives_damaged_lrc() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("lyrics");
    let mut random = 88_172_645_463_325_252u64;
    let mut next = move || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random as usize
    };
    for file in ["low-tide-radio.lrc", "lamplight-on-wet-sand.lrc", "breakwater.lrc"] {
        let bytes = std::fs::read(folder.join(file)).unwrap();
        for end in 0..bytes.len() {
            lyrics::parse(&bytes[..end]).iter().for_each(check);
        }
        for _ in 0..3_000 {
            let mut damaged = bytes.clone();
            for _ in 0..1 + next() % 20 {
                let at = next() % damaged.len();
                match next() % 4 {
                    0 => damaged[at] = next() as u8,
                    1 => damaged[at] = b"[]<>:.0123459\n"[next() % 14],
                    2 => drop(damaged.remove(at)),
                    _ => damaged.insert(at, b"[]<>:.09-+"[next() % 10]),
                }
            }
            lyrics::parse(&damaged).iter().for_each(check);
        }
    }
    // Hostile: only stamps, only word times, one endless line.
    for hostile in [
        "[00:01.00]".repeat(100_000),
        format!("[00:01.00]{}", "<00:01.00>".repeat(100_000)),
        "[00:01.00]x\n".repeat(80_000),
        format!("[00:01.00]{}", "ü".repeat(500_000)),
    ] {
        lyrics::parse(hostile.as_bytes()).iter().for_each(check);
    }
}
