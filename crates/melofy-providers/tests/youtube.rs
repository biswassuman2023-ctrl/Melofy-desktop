//! The YouTube Music catalogue against a small server with invented answers in the real form.
//! The test with the real service is ignored; run it with `--ignored --nocapture`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use melofy_net::HttpClient;
use melofy_provider_api::{Item, ItemId, ItemKind, Provider, ProviderError};
use melofy_providers::YouTubeMusic;
use melofy_providers::youtube::Filter;
use serde_json::{Value, json};

type Asked = Arc<Mutex<Vec<(String, Value)>>>;

/// Answers every request with what `answer` makes of its path and document; `None` is a 404.
fn serve(answer: impl Fn(&str, &Value) -> Option<Value> + Send + 'static) -> (YouTubeMusic, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let asked = Asked::default();
    let log = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let document: Value = serde_json::from_slice(&body).unwrap_or_default();
            let (status, body) = match answer(&path, &document) {
                Some(answer) => (200, answer.to_string()),
                None => (404, String::new()),
            };
            log.lock().unwrap().push((path, document));
            let head = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all((head + &body).as_bytes());
        }
    });
    (YouTubeMusic::at(HttpClient::new(), &address, &format!("{address}/player")), asked)
}

fn plain(text: &str) -> Value {
    json!({ "text": text })
}

fn link(text: &str, page: &str) -> Value {
    json!({ "text": text, "navigationEndpoint": { "browseEndpoint": { "browseId": page } } })
}

fn row(video: &str, columns: &[Vec<Value>]) -> Value {
    let columns: Vec<Value> = columns
        .iter()
        .map(|runs| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } }))
        .collect();
    json!({ "musicResponsiveListItemRenderer": { "flexColumns": columns, "playlistItemData": { "videoId": video } } })
}

fn simple(video: &str) -> Value {
    row(video, &[vec![plain(video)], vec![plain("Somebody")]])
}

fn titles(items: &[Item]) -> Vec<&str> {
    items.iter().map(|item| item.title.as_str()).collect()
}

#[test]
fn reads_a_song_with_everything() {
    let (music, asked) = serve(|_, _| {
        let runs = vec![
            plain("Song"),
            plain(" • "),
            link("Ana", "UCana"),
            plain(" & "),
            plain("Ben"),
            plain(" • "),
            link("Paper", "MPREpaper"),
            plain(" • "),
            plain("1:02:03"),
        ];
        let artist = json!({ "musicResponsiveListItemRenderer": {
            "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Ana" }] } } }],
            "navigationEndpoint": { "browseEndpoint": { "browseId": "UCana" } } } });
        let podcast = json!({ "musicTwoRowItemRenderer": { "title": { "runs": [{ "text": "Talk" }] },
            "navigationEndpoint": { "browseEndpoint": { "browseId": "MPSPtalk" } } } });
        let boat = row("boat1", &[vec![plain("Boat\u{202E}")], runs, vec![plain("12M plays")]]);
        Some(json!({ "contents": [boat, boat, artist, podcast, simple("bad id"), { "musicTwoRowItemRenderer": 5 }] }))
    });
    let found = music.search("boat", 10).unwrap();
    assert_eq!(titles(&found), ["Boat", "Ana"]);
    let song = &found[0];
    assert_eq!((song.id.as_str(), song.kind), ("song:boat1", ItemKind::Track));
    assert_eq!((song.artist.as_deref(), song.album.as_deref()), (Some("Ana & Ben"), Some("Paper")));
    assert_eq!(song.duration, Some(Duration::from_secs(3723)));
    assert_eq!((found[1].id.as_str(), found[1].kind, &found[1].artist), ("artist:UCana", ItemKind::Artist, &None));

    assert_eq!(titles(&music.find("boat", Filter::Songs, 10).unwrap()), ["Boat"]);
    assert!(music.search("  ", 10).unwrap().is_empty());
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].1["query"], "boat");
    assert!(asked[0].1["params"].is_null() && asked[1].1["params"].is_string());
}

#[test]
fn follows_a_long_playlist_to_its_end() {
    let (music, asked) = serve(|_, document| {
        let next = |token: &str| json!({ "continuationItemRenderer": { "continuationCommand": { "token": token } } });
        Some(match document["continuation"].as_str() {
            None => {
                json!({ "a": { "musicPlaylistShelfRenderer": { "contents": [simple("a"), simple("b"), next("2")] } },
                            "b": { "musicShelfRenderer": { "contents": [simple("suggestion")] } } })
            }
            Some("2") => json!({ "x": { "continuationItems": [simple("a"), simple("c"), next("3")] } }),
            // Points to itself and has nothing.
            Some(_) => json!({ "x": { "continuationItems": [next("3")] } }),
        })
    });
    let id = ItemId::new("playlist:VLlong");
    let page = music.list(Some(&id), 0, 2).unwrap();
    assert_eq!((titles(&page.items), page.next), (vec!["a", "b"], Some(2)));
    assert_eq!(asked.lock().unwrap().len(), 1);
    let page = music.list(Some(&id), 2, 50).unwrap();
    assert_eq!((titles(&page.items), page.next), (vec!["a", "c"], None));
    assert_eq!(asked.lock().unwrap().len(), 3);
}

#[test]
fn home_has_shelves_and_an_album_fills_its_songs() {
    let (music, asked) = serve(|_, document| {
        let shelf = |title: &str, row: Value| {
            json!({ "musicCarouselShelfRenderer": { "contents": [row],
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [{ "text": title }] } } } } })
        };
        Some(match document["browseId"].as_str()? {
            "FEmusic_home" => json!([shelf("Quick picks", simple("q")), shelf("Mixes", simple("m"))]),
            "MPREa" => json!({
                "header": { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Paper" }] },
                            "straplineTextOne": { "runs": [{ "text": "Ana" }] } } },
                "list": { "musicShelfRenderer": { "contents": [row("s", &[vec![plain("Sail")]])] } } }),
            _ => return None,
        })
    });
    let home = music.list(None, 0, 10).unwrap();
    assert_eq!(titles(&home.items), ["Quick picks", "Mixes"]);
    assert_eq!(titles(&music.list(Some(&home.items[1].id), 0, 10).unwrap().items), ["m"]);
    assert_eq!(asked.lock().unwrap().len(), 1, "shelves are remembered");

    let songs = music.list(Some(&ItemId::new("album:MPREa")), 0, 10).unwrap().items;
    assert_eq!((songs[0].artist.as_deref(), songs[0].album.as_deref()), (Some("Ana"), Some("Paper")));
    for id in ["album:MPREgone", "nothing", "song:a b", "shelf:FEmusic_home/9"] {
        assert_eq!(music.list(Some(&ItemId::new(id)), 0, 10), Err(ProviderError::NotFound), "{id}");
    }
}

#[test]
fn suggestions_are_completed_searches() {
    let line = |runs: Value| json!({ "searchSuggestionRenderer": { "suggestion": { "runs": runs } } });
    let (music, asked) = serve(move |_, _| {
        Some(json!({ "contents": [
            { "searchSuggestionsSectionRenderer": { "contents": [
                line(json!([{ "text": "low", "bold": true }, { "text": " tide" }])),
                line(json!([{ "text": "low tide" }])),
                line(json!([{ "text": "lowlands" }])),
            ] } },
            { "searchSuggestionsSectionRenderer": { "contents": [simple("a-song")] } },
        ] }))
    });
    let suggested = music.suggest("low").unwrap();
    assert_eq!(suggested.words, ["low tide", "lowlands"]);
    assert_eq!(titles(&suggested.items), ["a-song"]);
    assert!(music.suggest("  ").unwrap().words.is_empty());
    let asked = asked.lock().unwrap();
    assert_eq!((asked.len(), asked[0].1["input"].as_str()), (1, Some("low")));
}

#[test]
#[ignore = "needs the internet and the real service"]
fn the_real_service() {
    let music = YouTubeMusic::new(HttpClient::new());
    let show = |name: &str, items: &[Item]| {
        println!("{name}: {}", items.len());
        items.iter().take(4).for_each(|i| {
            println!("   {:?} | {} | {:?} | {:?} | {:?}", i.kind, i.title, i.artist, i.album, i.duration);
        });
        assert!(!items.is_empty(), "{name}");
    };
    show("everything", &music.search("low tide", 50).unwrap());
    let suggested = music.suggest("arij").unwrap();
    println!("suggestions: {:?}", suggested.words);
    show("suggested at once", &suggested.items);
    assert!(suggested.words.len() >= 3);
    let songs = music.find("blinding lights", Filter::Songs, 50).unwrap();
    show("songs", &songs);
    assert!(songs.iter().all(|s| s.artist.is_some() && s.duration.is_some()));
    let artists = music.find("the weeknd", Filter::Artists, 50).unwrap();
    show("artists", &artists);
    let albums = music.find("after hours", Filter::Albums, 50).unwrap();
    show("albums", &albums);
    let playlists = music.find("top 500 songs of all time", Filter::Playlists, 50).unwrap();
    show("playlists", &playlists);

    let all = |id: &ItemId| {
        let (mut items, mut next) = (Vec::new(), Some(0));
        while let Some(offset) = next.filter(|offset| *offset < 400) {
            let page = music.list(Some(id), offset, 100).unwrap();
            items.extend(page.items);
            next = page.next;
        }
        items
    };
    show("album", &all(&albums[0].id));
    show("playlist", &all(&playlists[0].id));
    show("artist page", &all(&artists[0].id));
    show("radio", &all(&YouTubeMusic::radio(&songs[0].id).unwrap()));
    let home = music.list(None, 0, 40).unwrap().items;
    show("home", &home);
    show("first shelf", &all(&home[0].id));
    let art = music.artwork(songs[0].artwork.as_ref().unwrap(), Some(300)).unwrap();
    println!("{art:?}");
    show("look up", &[music.look_up(&[songs[0].id.clone(), albums[0].id.clone()]).remove(1).unwrap()]);
    show("look up song", &[music.look_up(&[songs[0].id.clone()]).remove(0).unwrap()]);
}

/// What the settings "Same loudness" and "Hide explicit songs" need.
#[test]
#[ignore = "needs the internet and the real service"]
fn songs_say_how_loud_and_how_explicit_they_are() {
    let music = YouTubeMusic::new(HttpClient::new());
    for text in ["blinding lights the weeknd", "clair de lune debussy", "tum hi ho arijit singh"] {
        let song = music.find(text, Filter::Songs, 5).unwrap().remove(0);
        let gain = music.open(&song.id).unwrap().gain;
        println!("{}: {gain:?} dB, explicit {}", song.title, song.explicit);
        assert!(gain.is_some_and(|gain| gain.abs() < 30.0), "{text}");
    }
    let songs = music.find("wap cardi b", Filter::Songs, 20).unwrap();
    println!("explicit: {} of {}", songs.iter().filter(|song| song.explicit).count(), songs.len());
    assert!(songs.iter().any(|song| song.explicit));
}
