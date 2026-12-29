//! The way of an update against a pretended server. The texts are signed with a key made for this test
//! only, whose private half was thrown away.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use melofy_api::{Problem, UpdateStage, UpdateState, Updates};
use melofy_net::HttpClient;
use melofy_update::{Offer, Updater, hex};

const KEY: &str = "fde69720a836264b334a9cd8d0039b1cbf1bae0a25cda5fa5d0be8ec7a376a875d626a07a63fa7e74c56d8ea0e3be866d3fc7aea48db9a8e65122d935d51f63e";
const BODY: &str = "this is no program";
const NEW: &str = r#"{"signed":"{\"version\":\"99.1.0\",\"file\":\"melofy-setup-99.1.0.exe\",\"size\":18,\"sha256\":\"37167c6df3e31ebd4e94193ca3e381ea04d1036c26d7a4ce8fa567f460000795\",\"notes\":\"Better.\"}","signature":"BE6lgGXjoFle10lS8crdapZGVXiXyizmvUU3ZlxXt/3v9uAfrBvQmq/i7wjmIE8ciq1v1GvYTofJctcC7dszXA=="}"#;
const OLD: &str = r#"{"signed":"{\"version\":\"0.0.1\",\"file\":\"melofy-setup-0.0.1.exe\",\"size\":18,\"sha256\":\"37167c6df3e31ebd4e94193ca3e381ea04d1036c26d7a4ce8fa567f460000795\",\"notes\":\"Better.\"}","signature":"WzABLtMZx+J29gBdpqwP0C2Erclz7qrQADky9Cp5BFyWPApQPJkWeircWSYh3jMVyKQurHbUh9vTcUfbSkvUug=="}"#;
const OUTSIDE: &str = r#"{"signed":"{\"version\":\"99.1.0\",\"file\":\"../melofy.exe\",\"size\":18,\"sha256\":\"37167c6df3e31ebd4e94193ca3e381ea04d1036c26d7a4ce8fa567f460000795\",\"notes\":\"Better.\"}","signature":"SSPMppudZfIH5obajDDduWUWvzH7tGw1UP2I9jvMiSE3g97wCAYR9vUsLcxkXxQZYxBWJZEjNDpGTEele7/03g=="}"#;
const OTHER_USE: &str = r#"{"signed":"{\"version\":\"99.1.0\",\"file\":\"melofy-setup-99.1.0.exe\",\"size\":18,\"sha256\":\"37167c6df3e31ebd4e94193ca3e381ea04d1036c26d7a4ce8fa567f460000795\",\"notes\":\"Better.\"}","signature":"SHyqgfLiIzjpSL7+joxPSSGon3JY5k6YgXy02C2OQG1gmoPK88rcy2zg5m/odVM766cuITwNgBccW1Vjufb59Q=="}"#;

type Files = Arc<Mutex<Vec<(&'static str, String)>>>;

struct Test {
    updater: Updater,
    files: Files,
    data: PathBuf,
}

impl Drop for Test {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

fn test(name: &str, installed: bool) -> Test {
    let files = Files::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let place = format!("http://{}/new/", listener.local_addr().unwrap());
    let served = files.clone();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (mut asked, mut piece) = (Vec::new(), [0; 1024]);
            while !asked.ends_with(b"\r\n\r\n") {
                match stream.read(&mut piece) {
                    Ok(size @ 1..) => asked.extend(&piece[..size]),
                    _ => break,
                }
            }
            let asked = String::from_utf8_lossy(&asked).into_owned();
            let path = asked.split(' ').nth(1).unwrap_or_default().trim_start_matches("/new/").to_owned();
            let body = served.lock().unwrap().iter().find(|(name, _)| *name == path).map(|(_, body)| body.clone());
            let status = if body.is_some() { "200 OK" } else { "404 Not Found" };
            let body = body.unwrap_or_default();
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all((head + &body).as_bytes());
        }
    });
    let data = std::env::temp_dir().join(format!("melofy-update-{name}-{}", std::process::id()));
    let updater = Updater::with_key(HttpClient::new(), &data, Some(place), installed, hex(KEY).unwrap());
    Test { updater, files, data }
}

impl Test {
    fn serve(&self, name: &'static str, body: &str) {
        let mut files = self.files.lock().unwrap();
        files.retain(|(other, _)| *other != name);
        files.push((name, body.into()));
    }

    fn settled(&self) -> UpdateState {
        let begin = Instant::now();
        loop {
            let state = self.updater.state();
            if !matches!(state.stage, UpdateStage::Looking | UpdateStage::Loading(_) | UpdateStage::Installing) {
                return state;
            }
            assert!(begin.elapsed() < Duration::from_secs(20), "{state:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn look(&self) -> UpdateState {
        self.updater.look();
        self.settled()
    }

    fn left(&self) -> usize {
        std::fs::read_dir(self.data.join("update")).map_or(0, |all| all.count())
    }
}

#[test]
fn only_newer_versions_of_the_owner_are_offered() {
    let it = test("look", true);
    assert_eq!(it.look().stage, UpdateStage::Newest, "nothing is there");
    it.serve("update.json", OLD);
    assert_eq!(it.look().stage, UpdateStage::Newest, "an older one is no update");
    it.serve("update.json", NEW);
    let found = it.look();
    assert_eq!((found.stage, &*found.version, &*found.notes), (UpdateStage::Found, "99.1.0", "Better."));
    for wrong in [NEW.replace("99.1.0", "99.2.0"), OTHER_USE.into(), OUTSIDE.into(), "{}".into(), "<html>".into()] {
        it.serve("update.json", &wrong);
        let state = it.look();
        assert_eq!((state.stage, state.problem), (UpdateStage::Unknown, Some(Problem::NotPermitted)), "{wrong}");
    }
}

#[test]
fn the_key_of_melofy_accepts_no_other() {
    assert!(Offer::read(NEW.as_bytes(), &hex(KEY).unwrap()).is_some());
    let own = hex(include_str!("../src/key.pub")).expect("a whole key");
    assert!(Offer::read(NEW.as_bytes(), &own).is_none());
    assert!(Offer::read(NEW.as_bytes(), &[0; 64]).is_none());
}

#[test]
fn a_wrong_file_is_deleted_and_never_started() {
    let it = test("load", true);
    it.serve("update.json", NEW);
    it.look();
    let file = "melofy-setup-99.1.0.exe";
    for (body, why) in [
        (BODY.replace("no", "NO"), Problem::NotPermitted),
        (BODY[1..].into(), Problem::NotPermitted),
        (format!("{BODY}!"), Problem::Unsupported),
    ] {
        it.serve(file, &body);
        it.updater.install();
        let state = it.settled();
        assert_eq!((state.stage, state.problem), (UpdateStage::Found, Some(why)), "{body}");
        assert_eq!(it.left(), 0);
    }
    // The right one is kept and started, which Windows refuses here because it is no program.
    it.serve(file, BODY);
    it.updater.install();
    assert_eq!(it.settled().problem, Some(Problem::Unsupported));
    assert_eq!(it.left(), 1);
    // The next look tidies up.
    it.look();
    assert_eq!(it.left(), 0);
}

#[test]
fn a_copy_that_was_not_installed_changes_nothing() {
    let it = test("copy", false);
    it.serve("update.json", NEW);
    assert_eq!(it.look().stage, UpdateStage::Found);
    it.updater.install();
    assert_eq!(it.updater.state().stage, UpdateStage::Found);
    assert!(it.updater.page().starts_with("https://"));
}
