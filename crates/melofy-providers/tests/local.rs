//! The local folder: nothing outside it can be reached, and damaged files do no harm.

mod common;

use std::time::Duration;

use common::{TempFolder, id3, junction, png, wav};
use melofy_provider_api::{Health, ItemId, ItemKind, Lyrics, MediaLocation, Provider, ProviderError};
use melofy_providers::LocalFolder;

fn provider(folder: &TempFolder) -> LocalFolder {
    LocalFolder::new("pc", "This PC", folder.0.join("music"))
}

fn id(id: &str) -> ItemId {
    ItemId::new(id)
}

#[test]
fn ids_cannot_leave_the_folder() {
    let folder = TempFolder::new();
    let outside = folder.write("outside.wav", &wav(50, &[]));
    folder.write("outside.lrc", b"secret");
    folder.write("music/in/a.wav", &wav(50, &[]));
    let provider = provider(&folder);
    let absolute = outside.to_str().unwrap();
    let absolute_slashes = absolute.replace('\\', "/");
    let root_relative = absolute_slashes.split_once(':').unwrap().1.to_owned();
    let verbatim = format!(r"\\?\{absolute}");
    let share = format!(r"\\localhost\{}", absolute.replace(':', "$"));
    for hostile in [
        "../outside.wav",
        "in/../../outside.wav",
        r"..\outside.wav",
        r"in\..\..\outside.wav",
        r"in\a.wav",
        "./in/a.wav",
        "in//a.wav",
        "in/a.wav/",
        "/in/a.wav",
        "",
        absolute,
        &absolute_slashes,
        &root_relative,
        &verbatim,
        &share,
        &share.replace('\\', "/"),
        "C:outside.wav",
        "C:",
        "in/a.wav:stream",
        "in/a.wav::$DATA",
        "in/a.wav.",
        "in/a.wav ",
        "in/a.wav\0",
        "in/.. /../outside.wav",
        "in/?.wav",
        "in/*.wav",
        "CON",
        "con.wav",
        "in/NUL.wav",
        "in/nul .wav",
        "COM1.wav",
        "LPT¹.wav",
        "CONIN$",
        r"\\.\PhysicalDrive0",
        "GLOBALROOT/Device",
    ] {
        let error = provider.open(&id(hostile)).unwrap_err();
        assert_eq!(error, ProviderError::NotFound, "{hostile}");
        assert!(provider.look_up(&[id(hostile)])[0].is_err(), "{hostile}");
        assert!(provider.lyrics(&id(hostile)).is_err(), "{hostile}");
        assert!(provider.artwork(&id(hostile), None).is_err(), "{hostile}");
        assert!(provider.list(Some(&id(hostile)), 0, 10).is_err(), "{hostile}");
    }
    assert!(provider.open(&id("in/a.wav")).is_ok());
}

#[test]
fn links_are_not_followed() {
    let folder = TempFolder::new();
    folder.write("outside/b.wav", &wav(50, &[]));
    folder.write("music/a.wav", &wav(50, &[]));
    assert!(junction(&folder.0.join("music/link"), &folder.0.join("outside")));
    // A link in a circle must not matter either.
    assert!(junction(&folder.0.join("music/circle"), &folder.0.join("music")));
    let provider = provider(&folder);
    let names: Vec<_> = provider.list(None, 0, 10).unwrap().items.into_iter().map(|i| i.id).collect();
    assert_eq!(names, [id("a.wav")]);
    assert_eq!(provider.search("wav", 10).unwrap().len(), 1);
    assert_eq!(provider.open(&id("link/b.wav")).unwrap_err(), ProviderError::NotFound);
    assert_eq!(provider.list(Some(&id("link")), 0, 10).unwrap_err(), ProviderError::NotFound);
}

#[test]
fn reads_tags_lyrics_and_covers() {
    let folder = TempFolder::new();
    let tag = id3("Paper Boat", "Nobody Real", "Invented Album", "7", Some(&png(222)));
    folder.write("music/Album/7.wav", &wav(500, &tag));
    folder.write("music/Album/plain name.wav", &wav(250, &[]));
    folder.write("music/Album/Cover.PNG", &png(111));
    folder.write("music/Album/7.lrc", b"\xEF\xBB\xBF[00:01.00]gr\xC3\xBCn");
    folder.write("music/Album/plain name.lrc", b"\xFF\xFEg\0r\0\xFC\0n\0");
    folder.write("music/old.wav", &wav(50, &[]));
    folder.write("music/old.lrc", b"gr\xFCn");
    folder.write("music/big.wav", &wav(50, &[]));
    folder.write("music/big.lrc", &vec![b'x'; 600 * 1024]);
    let provider = provider(&folder);

    let items = provider.list(Some(&id("Album")), 0, 10).unwrap().items;
    assert_eq!(items.len(), 2);
    let tagged = &items[0];
    assert_eq!(tagged.title, "Paper Boat");
    assert_eq!(tagged.artist.as_deref(), Some("Nobody Real"));
    assert_eq!(tagged.album.as_deref(), Some("Invented Album"));
    assert_eq!(tagged.track_number, Some(7));
    assert_eq!(tagged.duration, Some(Duration::from_millis(500)));
    assert_eq!(items[1].title, "plain name");

    let lyrics = |name| provider.lyrics(&id(name));
    assert_eq!(lyrics("Album/7.wav"), Ok(Lyrics::Lrc("[00:01.00]grün".into())));
    assert_eq!(lyrics("Album/plain name.wav"), Ok(Lyrics::Lrc("grün".into())));
    assert_eq!(lyrics("old.wav"), Ok(Lyrics::Lrc("grün".into())));
    assert_eq!(lyrics("big.wav"), Err(ProviderError::NotFound));

    let cover = |name| provider.artwork(&id(name), None).map(|a| a.bytes.len());
    assert_eq!(cover("Album/7.wav"), Ok(222));
    assert_eq!(cover("Album/plain name.wav"), Ok(111));
    assert_eq!(cover("Album"), Ok(111));
    assert_eq!(cover("old.wav"), Err(ProviderError::NotFound));
}

#[test]
fn damaged_files_are_listed_without_panic() {
    let folder = TempFolder::new();
    let good = wav(20, &id3("T", "A", "B", "1", Some(&png(50))));
    let mut count = 0;
    for extension in ["wav", "mp3", "flac", "ogg", "m4a", "aac", "opus"] {
        for cut in [0, 1, 11, 13, 40, good.len() / 2, good.len() - 3] {
            let mut bytes = good[..cut].to_vec();
            for index in (0..bytes.len()).step_by(17) {
                bytes[index] ^= 0xFF;
            }
            folder.write(&format!("music/{cut}.{extension}"), &bytes);
            count += 1;
        }
        // Right at the start, then nonsense with huge sizes.
        for start in
            [&b"ID3\x04\0\0\x7F\x7F\x7F\x7F"[..], b"fLaC\x04\xFF\xFF\xFF", b"OggS", b"\xFF\xFF\xFF\xFFftypM4A "]
        {
            folder
                .write(&format!("music/{:02x}{}.{extension}", start[0], start.len()), &[start, &[0xFF; 200]].concat());
            count += 1;
        }
    }
    let provider = provider(&folder);
    let items = provider.list(None, 0, 500).unwrap().items;
    assert_eq!(items.len(), count);
    for item in items {
        let _ = provider.artwork(&item.id, None);
    }
}

#[test]
fn lists_folders_first_and_only_audio() {
    let folder = TempFolder::new();
    for name in ["b.wav", "A.WAV", "z/x.wav", "notes.txt", "x.exe"] {
        folder.write(&format!("music/{name}"), &wav(10, &[]));
    }
    let deep = "d/".repeat(20);
    folder.write(&format!("music/{deep}deep.wav"), &wav(10, &[]));
    let provider = provider(&folder);
    let page = provider.list(None, 0, 10).unwrap();
    let ids: Vec<_> = page.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["d", "z", "A.WAV", "b.wav"]);
    assert_eq!(page.items[0].kind, ItemKind::Folder);
    assert_eq!(provider.open(&id("notes.txt")).unwrap_err(), ProviderError::NotFound);
    assert_eq!(provider.open(&id("z")).unwrap_err(), ProviderError::NotFound);
    // Sixteen levels are the limit.
    assert_eq!(provider.search("deep", 10).unwrap(), []);
    assert_eq!(provider.open(&id(&format!("{deep}deep.wav"))).unwrap_err(), ProviderError::NotFound);
}

#[test]
fn a_missing_folder_is_offline() {
    let folder = TempFolder::new();
    let provider = provider(&folder);
    assert_eq!(provider.health(), Health::Offline);
    assert_eq!(provider.open(&id("a.wav")).unwrap_err(), ProviderError::Offline);
    // It works as soon as the disk is back.
    folder.write("music/a.wav", &wav(10, &[]));
    assert_eq!(provider.health(), Health::Working);
    assert!(matches!(provider.open(&id("a.wav")).unwrap().location, MediaLocation::File(_)));
}
