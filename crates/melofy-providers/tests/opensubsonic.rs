//! Protocol, sign-in and hostile answers, against the fake server.

mod common;

use std::time::Duration;

use common::server::{FakeServer, KEY, PASSWORD, USER, failed, ok};
use common::{noise, open_handle, read_patiently};
use melofy_net::HttpClient;
use melofy_provider_api::{Health, ItemId, LyricLine, Lyrics, Provider, ProviderError};
use melofy_providers::{Auth, OpenSubsonic, Secret, ServerConfig};

fn key(key: &str) -> Auth {
    Auth::ApiKey(Secret::new(key))
}

fn password(password: &str) -> Auth {
    Auth::Token { user: USER.into(), password: Secret::new(password) }
}

fn connect(address: String, auth: Auth) -> OpenSubsonic {
    let config = ServerConfig { id: "home".into(), name: "Home".into(), address, auth };
    OpenSubsonic::new(HttpClient::new(), config).unwrap()
}

fn song() -> ItemId {
    ItemId::new("song:so-1")
}

#[test]
fn signs_in_as_the_specification_says() {
    let server = FakeServer::new(noise(1000));
    let provider = connect(server.base(), key(KEY));
    assert_eq!(provider.health(), Health::Working);
    let request = server.requests().remove(0);
    assert_eq!(request.path, "/rest/ping");
    assert_eq!(request.parameter("apiKey"), Some(KEY));
    for name in ["u", "p", "t", "s"] {
        assert_eq!(request.parameter(name), None);
    }
    for (name, value) in [("v", "1.16.1"), ("c", "Melofy"), ("f", "json")] {
        assert_eq!(request.parameter(name), Some(value));
    }

    // The public method is asked without the key.
    assert_eq!(provider.extensions().unwrap().len(), 2);
    provider.extensions().unwrap();
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].parameter("apiKey"), None);
}

#[test]
fn never_sends_the_password() {
    let server = FakeServer::new(noise(1000));
    let provider = connect(server.base(), password(PASSWORD));
    assert_eq!(provider.health(), Health::Working);
    assert_eq!(provider.health(), Health::Working);
    let requests = server.requests();
    assert_ne!(requests[0].parameter("s"), requests[1].parameter("s"));
    assert!(requests[0].parameter("s").unwrap().len() >= 6);
    assert!(!format!("{requests:?}").contains(PASSWORD));
}

#[test]
fn wrong_secrets_need_a_sign_in() {
    let server = FakeServer::new(noise(1000));
    for auth in [key("wrong"), password("wrong")] {
        let provider = connect(server.base(), auth);
        assert_eq!(provider.health(), Health::NeedsSignIn);
        assert_eq!(provider.open(&song()).unwrap_err(), ProviderError::NeedsSignIn);
        assert_eq!(provider.artwork(&ItemId::new("cover:cov-1"), None), Err(ProviderError::NeedsSignIn));
    }
}

#[test]
fn error_codes() {
    use ProviderError::{NeedsSignIn, NotFound, NotPermitted, Unsupported};
    let server = FakeServer::new(Vec::new());
    let provider = connect(server.base(), key(KEY));
    for (code, expected) in [
        (0, Unsupported),
        (10, Unsupported),
        (20, Unsupported),
        (30, Unsupported),
        (40, NeedsSignIn),
        (41, NeedsSignIn),
        (42, NeedsSignIn),
        (43, NeedsSignIn),
        (44, NeedsSignIn),
        (50, NotPermitted),
        (60, NotPermitted),
        (70, NotFound),
    ] {
        server.set(|b| b.json = Some(failed(code).into()));
        let error = provider.open(&song()).unwrap_err();
        assert_eq!(error, expected, "{code}");
        assert!(!format!("{error:?} {error}").contains(KEY));
    }
}

#[test]
fn hostile_answers() {
    let server = FakeServer::new(Vec::new());
    let provider = connect(server.base(), key(KEY));
    let deep = |n: usize| "[".repeat(n) + &"]".repeat(n);
    let song = |fields: &str| ok(&format!(r#""song":{{{fields}}}"#));
    for json in [
        String::new(),
        "null".into(),
        "[]".into(),
        "<subsonic-response/>".into(),
        r#"{"subsonic-response":{"status":"ok""#.into(),
        r#"{"subsonic-response":{"status":"perhaps"}}"#.into(),
        r#"{"subsonic-response":{"status":"failed"}}"#.into(),
        r#"{"subsonic-response":{"status":"ok"}} trailing"#.into(),
        r#"{"subsonic-response":{"status":"ok","status":"ok"}}"#.into(),
        ok(""),
        song(""),
        song(r#""id":1,"title":"number instead of text""#),
        song(r#""id":"so-1","title":"x","size":-1"#),
        song(r#""id":"so-1","title":"x","duration":1e99"#),
        ok(&format!(r#""song":{}"#, deep(100_000))),
        deep(1_000_000),
        ok(&format!(r#""filler":"{}""#, "x".repeat(5 * 1024 * 1024))),
    ] {
        server.set(|b| b.json = Some(json.clone().into()));
        let error = provider.open(&self::song()).unwrap_err();
        assert_eq!(error, ProviderError::Unsupported, "{json:.80}");
    }
    // The size limit also holds when the server does not announce the size.
    server.set(|b| b.json_without_length = true);
    assert_eq!(provider.open(&self::song()).unwrap_err(), ProviderError::Unsupported);
    assert_eq!(provider.health(), Health::Limited);
}

#[test]
fn text_is_made_harmless() {
    let server = FakeServer::new(Vec::new());
    let provider = connect(server.base(), key(KEY));
    let title = "x".repeat(100_000);
    let json = ok(&format!(r#""song":{{"id":"a","title":" \u202eab\nc{title}","artist":"\u0000"}}"#));
    server.set(|b| b.json = Some(json.into()));
    let item = provider.look_up(&[song()]).remove(0).unwrap();
    assert!(item.title.starts_with("abcx") && item.title.len() == 500);
    assert_eq!(item.artist, None);
}

#[test]
fn busy_and_offline() {
    let server = FakeServer::new(Vec::new());
    let provider = connect(server.base(), key(KEY));
    server.set(|b| (b.busy, b.retry_after) = (1, Some("7".into())));
    let busy = ProviderError::Busy { retry_after: Some(Duration::from_secs(7)) };
    assert_eq!(provider.open(&song()).unwrap_err(), busy);
    server.set(|b| (b.busy, b.retry_after) = (1, None));
    assert_eq!(provider.health(), Health::Limited);
    server.set(|b| b.delay = Duration::from_millis(300));
    assert_eq!(provider.health(), Health::Working);

    let address = server.base();
    drop(server);
    std::thread::sleep(Duration::from_millis(50));
    let provider = connect(address, key(KEY));
    assert_eq!(provider.health(), Health::Offline);
    assert_eq!(provider.search("Paper", 5), Err(ProviderError::Offline));
    // Refused before anything is sent.
    let public = connect("http://93.184.216.34".into(), key(KEY));
    assert_eq!(public.open(&song()).unwrap_err(), ProviderError::NotPermitted);
}

#[test]
fn an_expired_song_address_is_renewed() {
    let bytes = noise(500_000);
    let server = FakeServer::new(bytes.clone());
    let provider = connect(server.base(), password(PASSWORD));
    let mut song = open_handle(provider.open(&song()).unwrap()).unwrap();
    let mut start = vec![0; 100];
    song.read_exact(&mut start).unwrap();
    server.expire_addresses();
    start.extend(read_patiently(&mut song).unwrap());
    assert!(start == bytes);
    let streams: Vec<_> =
        server.requests().into_iter().filter(|r| r.path == "/rest/stream").collect();
    assert!(streams.iter().all(|r| r.parameter("format") == Some("raw")));
    assert!(streams.iter().all(|r| r.parameter("id") == Some("so-1")));
}

#[test]
fn lyrics_with_times() {
    let server = FakeServer::new(Vec::new());
    let provider = connect(server.base(), key(KEY));
    let line = |start, text: &str| LyricLine {
        start: Some(Duration::from_millis(start)),
        text: text.into(),
    };
    let expected = vec![line(0, "a boat of paper"), line(1500, ""), line(2500, "sails away")];
    assert_eq!(provider.lyrics(&song()), Ok(Lyrics::Lines(expected)));
    assert_eq!(provider.lyrics(&ItemId::new("song:so-2")), Err(ProviderError::NotFound));

    // Without the extension the method is not even tried.
    let old = FakeServer::new(Vec::new());
    old.set(|b| b.no_lyrics = true);
    let provider = connect(old.base(), key(KEY));
    assert_eq!(provider.lyrics(&song()), Err(ProviderError::NotFound));
    assert_eq!(old.requests().len(), 1);
}

#[test]
fn covers() {
    let server = FakeServer::new(Vec::new());
    let provider = connect(server.base(), key(KEY));
    provider.artwork(&ItemId::new("cover:cov-1"), Some(64)).unwrap();
    assert_eq!(server.requests()[0].parameter("size"), Some("64"));
    provider.artwork(&ItemId::new("album:al-1"), None).unwrap();
    let missing = provider.artwork(&ItemId::new("cover:none"), None);
    assert_eq!(missing, Err(ProviderError::NotFound));
    server.set(|b| b.cover = b"<svg/>".to_vec());
    let odd = provider.artwork(&ItemId::new("cover:cov-1"), None);
    assert_eq!(odd, Err(ProviderError::Unsupported));
}

#[test]
fn secrets_are_not_shown() {
    let config = ServerConfig {
        id: "home".into(),
        name: "Home".into(),
        address: "https://music.example".into(),
        auth: password(PASSWORD),
    };
    let shown = format!("{config:?} {:?} {:?}", key(KEY), connect(config.address.clone(), key(KEY)));
    assert!(!shown.contains(PASSWORD) && !shown.contains(KEY), "{shown}");
}
