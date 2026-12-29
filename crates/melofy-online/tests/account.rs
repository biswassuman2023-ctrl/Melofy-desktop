//! Signing in and the user's own lists, against a small server that answers like Google. The
//! "browser" is a thread that follows the address, as the user's own would after a click on Allow.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use melofy_api::*;
use melofy_demo::DemoLibrary;
use melofy_net::HttpClient;
use melofy_online::{Browser, History, Lrclib, OnlineLibrary, Own, Saved};
use melofy_providers::YouTubeMusic;
use melofy_providers::youtube::account::{GoogleAccount, Places};
use serde_json::{Value, json};
use url::Url;

const ID: &str = "123-abc.apps.googleusercontent.com";

/// What the pretended Google knows.
#[derive(Default)]
struct Google {
    /// Of the last question, to check the proof of the answer.
    challenge: String,
    asked: Vec<String>,
    /// The user has taken the permission back.
    ended: bool,
}

type Shared = Arc<Mutex<Google>>;

fn fields(text: &str) -> HashMap<String, String> {
    url::form_urlencoded::parse(text.as_bytes()).into_owned().collect()
}

fn video(id: &str, title: &str, category: &str) -> Value {
    json!({ "id": id, "contentDetails": { "duration": "PT3M20S" }, "snippet": {
        "title": title, "channelTitle": "Somebody - Topic", "categoryId": category,
        "thumbnails": { "medium": { "url": format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg") } } } })
}

fn answer(google: &Shared, path: &str, form: &HashMap<String, String>, bearer: &str) -> (u16, Value) {
    let (path, question) = path.split_once('?').unwrap_or((path, ""));
    let question = fields(question);
    let of = |name: &str| question.get(name).map_or("", String::as_str);
    let mut google = google.lock().unwrap();
    google.asked.push(format!("{path} {}", of("playlistId")).trim().into());
    if path == "/token" {
        assert_eq!((&*form["client_id"], &*form["client_secret"]), (ID, "s3cret"));
        if google.ended {
            return (400, json!({ "error": "invalid_grant" }));
        }
        if form["grant_type"] == "refresh_token" {
            assert_eq!(form["refresh_token"], "lasting");
            return (200, json!({ "access_token": "second", "expires_in": 3600 }));
        }
        assert_eq!((&*form["code"], form["code_verifier"].len()), ("code-1", 43));
        assert!(!google.challenge.is_empty() && google.challenge != form["code_verifier"]);
        // Ends at once, so that the next question needs a new one.
        let scope = "https://www.googleapis.com/auth/youtube.readonly";
        return (200, json!({ "access_token": "first", "refresh_token": "lasting", "expires_in": 61, "scope": scope }));
    }
    if path == "/revoke" {
        assert_eq!(form["token"], "lasting");
        return (200, json!({}));
    }
    if google.ended || !["Bearer first", "Bearer second"].contains(&bearer) {
        return (401, json!({}));
    }
    let row = |id: &str| json!({ "contentDetails": { "videoId": id } });
    let answer = match (path, of("playlistId"), of("pageToken")) {
        ("/data/channels", ..) => json!({ "items": [{ "snippet": { "title": "Test Person" } }] }),
        ("/data/playlists", ..) => json!({ "items": [
            { "id": "PLnight", "snippet": { "title": "Night drive" }, "contentDetails": { "itemCount": 2 } },
            { "id": "PLempty", "snippet": { "title": "Empty" }, "contentDetails": { "itemCount": 0 } }] }),
        ("/data/playlistItems", "LL", "") => {
            json!({ "nextPageToken": "more", "items": [row("one"), row("talk"), row("gone")] })
        }
        ("/data/playlistItems", "LL", "more") => json!({ "items": [row("two")] }),
        ("/data/playlistItems", "PLnight", "") => json!({ "items": [row("two"), row("talk")] }),
        ("/data/videos", ..) => {
            let all = [video("one", "One", "10"), video("two", "Two", "10"), video("talk", "A talk", "22")];
            let wanted: Vec<&str> = of("id").split(',').collect();
            json!({ "items": all.into_iter().filter(|v| wanted.contains(&v["id"].as_str().unwrap())).collect::<Vec<_>>() })
        }
        other => panic!("{other:?}"),
    };
    (200, answer)
}

fn serve(mut stream: TcpStream, google: &Shared) -> Option<()> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok().filter(|n| *n > 0)?;
        let path = line.split(' ').nth(1)?.to_owned();
        let (mut length, mut bearer) = (0, String::new());
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).ok()?;
            match line.trim().split_once(':') {
                Some((name, value)) if name.eq_ignore_ascii_case("content-length") => {
                    length = value.trim().parse().ok()?
                }
                Some((name, value)) if name.eq_ignore_ascii_case("authorization") => bearer = value.trim().into(),
                Some(_) => {}
                None => break,
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        let (status, answer) = answer(google, &path, &fields(&String::from_utf8(body).ok()?), &bearer);
        let body = answer.to_string();
        write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{body}", body.len()).ok()?;
    }
}

/// How the pretended user answers on Google's page.
#[derive(Clone, Copy, PartialEq)]
enum User {
    Allows,
    Refuses,
    NeverComes,
}

struct Bench {
    library: Arc<OnlineLibrary>,
    vault: Arc<MemoryVault>,
    google: Shared,
}

fn visit(address: &str) -> String {
    let url = Url::parse(address).unwrap();
    let mut stream = TcpStream::connect((url.host_str().unwrap(), url.port().unwrap())).unwrap();
    write!(stream, "GET {}?{} HTTP/1.1\r\nHost: x\r\n\r\n", url.path(), url.query().unwrap_or("")).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
}

impl Bench {
    fn new(user: User) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let google = Shared::default();
        let shared = google.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = shared.clone();
                thread::spawn(move || serve(stream, &shared));
            }
        });
        let places = Places {
            authorize: "https://accounts.example/auth".into(),
            token: format!("{address}/token"),
            revoke: format!("{address}/revoke"),
            data: format!("{address}/data"),
        };
        let shared = google.clone();
        let browser: Browser = Arc::new(move |page| {
            let question: HashMap<String, String> = Url::parse(page).unwrap().query_pairs().into_owned().collect();
            assert_eq!((&*question["client_id"], &*question["code_challenge_method"]), (ID, "S256"));
            assert!(question["scope"].ends_with("youtube.readonly"), "it asks for reading only");
            shared.lock().unwrap().challenge = question["code_challenge"].clone();
            let (back, state) = (question["redirect_uri"].clone(), question["state"].clone());
            thread::spawn(move || {
                // A page of somebody else cannot slip in an answer of its own.
                assert!(visit(&format!("{back}/?code=evil&state=guess")).starts_with("HTTP/1.1 404"));
                match user {
                    User::Allows => {
                        assert!(visit(&format!("{back}/?code=code-1&state={state}")).contains("go back to Melofy"))
                    }
                    User::Refuses => {
                        assert!(visit(&format!("{back}/?error=access_denied&state={state}")).contains("not given"))
                    }
                    User::NeverComes => {}
                }
            });
            true
        });
        let (client, vault) = (HttpClient::new(), Arc::new(MemoryVault::default()));
        let music = YouTubeMusic::at(client.clone(), &format!("{address}/v1"), &format!("{address}/v1/player"));
        let account = GoogleAccount::at(client.clone(), vault.clone(), places);
        let own = Own { account, history: History::new(None), saved: Saved::new(None), browser };
        let lrclib = Lrclib::at(client.clone(), &format!("{address}/lrclib"));
        let library = OnlineLibrary::with(Arc::new(DemoLibrary::new(None)), client, music, lrclib, own).unwrap();
        Self { library: Arc::new(library), vault, google }
    }

    fn until(&self, what: &str, test: impl Fn() -> bool) {
        let begin = Instant::now();
        while !test() {
            assert!(begin.elapsed() < Duration::from_secs(10), "{what}: {:?}", self.library.account_state());
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn stage(&self) -> AccountStage {
        self.library.account_state().stage
    }

    fn sign_in(&self) {
        self.library.set_key(ID, " s3cret ");
        assert_eq!(self.stage(), AccountStage::SignedOut);
        self.library.sign_in();
        assert_eq!(self.stage(), AccountStage::Waiting);
    }

    fn titles(&self) -> Vec<String> {
        let own = self.library.playlists("").iter().copied().filter(|id| id.is_online()).collect::<Vec<_>>();
        own.iter().map(|id| self.library.playlist(*id).unwrap().title.to_string()).collect()
    }

    fn songs(&self, title: &str) -> Vec<String> {
        let found = self.library.playlists(title);
        let list = *found.iter().find(|id| id.is_online()).unwrap();
        self.until("the songs", || {
            self.library.playlist_songs(list);
            self.library.state(list) == ListState::Ready
        });
        self.library.playlist_songs(list).iter().map(|id| self.library.song(*id).unwrap().title.to_string()).collect()
    }
}

#[test]
fn signing_in_brings_the_lists_and_signing_out_takes_them_away() {
    let b = Bench::new(User::Allows);
    assert_eq!((b.stage(), b.titles().len()), (AccountStage::NoKey, 0));
    b.library.set_key("not a key", "x");
    assert_eq!(b.library.account_state().problem, Some(Problem::Unsupported));
    b.sign_in();
    b.until("signed in", || b.stage() == AccountStage::SignedIn);
    assert_eq!(b.library.account_state().name, "Test Person");
    b.until("the playlists", || b.titles() == ["Liked songs", "Night drive", "Empty"]);
    // The talk is no music, and one video is gone.
    assert_eq!(b.songs("liked"), ["One", "Two"]);
    // In a playlist everything stays that the user has put there.
    assert_eq!(b.songs("NIGHT"), ["Two", "A talk"]);
    let id = b.library.playlists("night")[0];
    let list = b.library.playlist(id).unwrap();
    assert_eq!(
        (&*list.note, b.library.song(b.library.playlist_songs(id)[0]).unwrap().length.as_secs()),
        ("2 songs", 200)
    );
    b.library.sign_out();
    b.until("signed out", || b.stage() == AccountStage::SignedOut);
    assert!(b.titles().is_empty() && b.library.playlist_songs(id).is_empty());
    assert_eq!(b.vault.read("google permission"), None);
    assert!(b.google.lock().unwrap().asked.contains(&"/revoke".into()), "Google was told as well");
}

#[test]
fn a_permission_that_has_ended_asks_for_a_new_sign_in() {
    let b = Bench::new(User::Allows);
    b.sign_in();
    b.until("signed in", || b.stage() == AccountStage::SignedIn);
    b.google.lock().unwrap().ended = true;
    let list = b.library.playlists("liked")[0];
    b.library.playlist_songs(list);
    b.until("signed out", || b.stage() == AccountStage::SignedOut);
    assert_eq!(b.library.account_state().problem, Some(Problem::NeedsSignIn));
}

#[test]
fn a_no_is_a_no_and_waiting_can_be_ended() {
    let b = Bench::new(User::Refuses);
    b.sign_in();
    b.until("the answer", || b.stage() == AccountStage::SignedOut);
    assert_eq!(b.library.account_state().problem, Some(Problem::NotPermitted));
    let b = Bench::new(User::NeverComes);
    b.sign_in();
    thread::sleep(Duration::from_millis(100));
    b.library.cancel();
    b.until("the end", || b.stage() == AccountStage::SignedOut);
    assert_eq!(b.library.account_state().problem, None);
}
