//! Reading a song from a server that behaves well, badly, and very badly.

mod common;

use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::server::FakeServer;
use common::{QUICK, is_temporary, noise, read_patiently};
use melofy_net::{Address, HttpClient, HttpSource, NetError, Renew};

const LENGTH: usize = 700_000;

fn never() -> melofy_net::Cancelled {
    Arc::new(|| false)
}

fn open(server: &FakeServer, renew: Option<Renew>) -> std::io::Result<HttpSource> {
    let address = Address::new(server.plain("t0"));
    HttpSource::open(&HttpClient::new(), address, renew, QUICK, never())
}

/// Hands out `t1`, `t2`, ... and counts.
fn renewals(server: &FakeServer) -> (Renew, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let (counter, base) = (count.clone(), server.plain("t"));
    let renew: Renew = Arc::new(move || {
        let number = counter.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(Address::new(format!("{base}{number}")))
    });
    (renew, count)
}

#[test]
fn reads_the_whole_song_over_one_connection() {
    let song = noise(LENGTH);
    let server = FakeServer::new(song.clone());
    let mut source = open(&server, None).unwrap();
    assert_eq!((source.len(), source.is_seekable()), (Some(LENGTH as u64), true));
    assert!(read_patiently(&mut source).unwrap() == song);
    assert_eq!(server.requests().len(), LENGTH.div_ceil(QUICK.piece));
    assert_eq!(server.connections(), 1);
    assert_eq!(source.read(&mut [0; 10]).unwrap(), 0);
}

#[test]
fn stays_only_a_little_ahead() {
    let server = FakeServer::new(noise(LENGTH));
    let mut source = open(&server, None).unwrap();
    source.read_exact(&mut [0; 10]).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(server.requests().len(), 1 + QUICK.ahead);
}

#[test]
fn seeks() {
    let song = noise(LENGTH);
    let server = FakeServer::new(song.clone());
    let mut source = open(&server, None).unwrap();
    let mut buffer = [0; 5_000];
    for position in [650_000, 3, 65_530, 400_001, 399_000, 694_999, 0, 131_072] {
        assert_eq!(source.seek(SeekFrom::Start(position as u64)).unwrap(), position as u64);
        source.read_exact(&mut buffer).unwrap();
        assert!(buffer[..] == song[position..position + buffer.len()], "at {position}");
    }
    assert_eq!(source.seek(SeekFrom::End(-10)).unwrap(), LENGTH as u64 - 10);
    assert_eq!(source.seek(SeekFrom::Current(4)).unwrap(), LENGTH as u64 - 6);
    assert!(read_patiently(&mut source).unwrap() == song[LENGTH - 6..]);
    assert_eq!(source.seek(SeekFrom::Current(i64::MIN)).unwrap_err().kind(), ErrorKind::InvalidInput);
    source.seek(SeekFrom::Start(u64::MAX)).unwrap();
    assert_eq!(source.read(&mut buffer).unwrap(), 0);
}

#[test]
fn continues_at_the_exact_byte_after_a_lost_connection() {
    let song = noise(LENGTH);
    let server = FakeServer::new(song.clone());
    // The second answer ends after 10001 bytes, and the attempt after it at once.
    server.set(|b| b.drops = [None, Some(10_001), Some(0)].into());
    let mut source = open(&server, None).unwrap();
    assert!(read_patiently(&mut source).unwrap() == song);
    let starts: Vec<u64> = server.requests().iter().filter_map(|r| r.range_start()).collect();
    let broken = QUICK.piece as u64;
    assert_eq!(starts[..4], [0, broken, broken + 10_001, broken + 10_001]);
}

#[test]
fn waits_as_long_as_the_server_asks() {
    let song = noise(LENGTH);
    let server = FakeServer::new(song.clone());
    server.set(|b| (b.busy, b.retry_after) = (1, Some("1".into())));
    assert_eq!(open(&server, None).unwrap_err().kind(), ErrorKind::TimedOut);

    let mut source = open(&server, None).unwrap();
    source.read_exact(&mut [0; 1]).unwrap();
    // Until everything that is wanted ahead has arrived.
    std::thread::sleep(Duration::from_millis(300));
    let before = server.requests().len();
    server.set(|b| b.busy = 1);
    source.seek(SeekFrom::Start(600_000)).unwrap();
    assert!(read_patiently(&mut source).unwrap() == song[600_000..]);
    let requests = server.requests();
    let pause = requests[before + 1].at - requests[before].at;
    assert!(pause >= Duration::from_millis(990), "{pause:?}");
}

#[test]
fn renews_an_expired_address_once() {
    let song = noise(LENGTH);
    for status in [401, 403, 410] {
        let server = FakeServer::new(song.clone());
        let (renew, count) = renewals(&server);
        let mut source = open(&server, Some(renew)).unwrap();
        source.read_exact(&mut [0; 1]).unwrap();
        server.set(|b| b.refusal = Some(status));
        server.expire_addresses();
        source.seek(SeekFrom::Start(600_000)).unwrap();
        assert!(read_patiently(&mut source).unwrap() == song[600_000..], "{status}");
        assert_eq!(count.load(Ordering::SeqCst), 1);
        // Later in the same song it may happen again.
        server.expire_addresses();
        source.seek(SeekFrom::Start(0)).unwrap();
        assert!(read_patiently(&mut source).unwrap() == song);
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}

#[test]
fn a_refusal_after_the_renewal_is_final() {
    let server = FakeServer::new(noise(1000));
    server.set(|b| b.expired = ["t0", "t1", "t2"].map(String::from).into());
    let (renew, count) = renewals(&server);
    assert_eq!(open(&server, Some(renew)).unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!((count.load(Ordering::SeqCst), server.requests().len()), (1, 2));
    assert_eq!(open(&server, None).unwrap_err().kind(), ErrorKind::PermissionDenied);
    server.set(|b| b.refusal = Some(410));
    assert_eq!(open(&server, None).unwrap_err().kind(), ErrorKind::NotFound);
}

#[test]
fn cancelling_ends_a_waiting_read_quickly() {
    let server = FakeServer::new(noise(LENGTH));
    server.set(|b| b.stall_after = Some(1000));
    let cancel = Arc::new(AtomicBool::new(false));
    let check = cancel.clone();
    let address = Address::new(server.plain("t0"));
    let options = melofy_net::SourceOptions { patience: Duration::from_secs(2), ..QUICK };
    let cancelled: melofy_net::Cancelled = Arc::new(move || check.load(Ordering::SeqCst));
    let mut source =
        HttpSource::open(&HttpClient::new(), address, None, options, cancelled).unwrap();
    source.read_exact(&mut [0; 1000]).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        cancel.store(true, Ordering::SeqCst);
    });
    let started = Instant::now();
    let error = source.read(&mut [0; 10]).unwrap_err();
    // Not `Interrupted`, which the standard library would repeat forever.
    assert_eq!(error.kind(), ErrorKind::Other);
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
fn a_silent_server_is_a_temporary_failure() {
    let song = noise(LENGTH);
    let server = FakeServer::new(song.clone());
    server.set(|b| b.stall_after = Some(1000));
    let mut source = open(&server, None).unwrap();
    source.read_exact(&mut [0; 1000]).unwrap();
    let started = Instant::now();
    assert_eq!(source.read(&mut [0; 10]).unwrap_err().kind(), ErrorKind::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(2));
    server.set(|b| b.stall_after = None);
    assert!(read_patiently(&mut source).unwrap() == song[1000..]);
}

#[test]
fn a_changed_length_is_final() {
    let server = FakeServer::new(noise(LENGTH));
    let mut source = open(&server, None).unwrap();
    source.read_exact(&mut [0; 1]).unwrap();
    server.set(|b| b.song = Arc::new(noise(LENGTH - 1)));
    source.seek(SeekFrom::Start(600_000)).unwrap();
    assert_eq!(read_patiently(&mut source).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn a_wrong_length_never_looks_like_the_end() {
    let server = FakeServer::new(noise(100_000));
    server.set(|b| b.wrong_length = 50_000);
    let mut source = open(&server, None).unwrap();
    assert_eq!(read_patiently(&mut source).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn works_without_ranges() {
    let song = noise(LENGTH);
    let server = FakeServer::new(song.clone());
    server.set(|b| {
        b.ignore_ranges = true;
        b.drops = [Some(200_003)].into();
    });
    let mut source = open(&server, None).unwrap();
    assert_eq!((source.len(), source.is_seekable()), (Some(LENGTH as u64), false));
    assert_eq!(source.seek(SeekFrom::Start(9)).unwrap_err().kind(), ErrorKind::Unsupported);
    assert_eq!(source.stream_position().unwrap(), 0);
    assert!(read_patiently(&mut source).unwrap() == song);
    assert_eq!(server.requests().len(), 2);

    server.set(|b| b.no_length = true);
    let mut source = open(&server, None).unwrap();
    assert_eq!(source.len(), None);
    assert!(read_patiently(&mut source).unwrap() == song);
}

#[test]
fn a_server_that_stops_honouring_ranges_is_noticed() {
    let server = FakeServer::new(noise(LENGTH));
    let mut source = open(&server, None).unwrap();
    source.read_exact(&mut [0; 1]).unwrap();
    server.set(|b| b.ignore_ranges = true);
    source.seek(SeekFrom::Start(600_000)).unwrap();
    assert_eq!(read_patiently(&mut source).unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn opening_can_fail() {
    let server = FakeServer::new(Vec::new());
    let mut empty = open(&server, None).unwrap();
    assert!(empty.is_empty() && empty.read(&mut [0; 4]).unwrap() == 0);

    let client = HttpClient::new();
    let try_open = |url: String| {
        HttpSource::open(&client, Address::new(url), None, QUICK, never()).unwrap_err()
    };
    assert_eq!(try_open(format!("{}/missing", server.base())).kind(), ErrorKind::NotFound);
    // A message instead of sound, sent with status 200.
    let page = try_open(format!("{}/rest/ping", server.base()));
    assert_eq!(page.kind(), ErrorKind::PermissionDenied);
    for url in ["http://93.184.216.34/a", "ftp://127.0.0.1/a", "nonsense"] {
        assert_eq!(try_open(url.into()).kind(), ErrorKind::PermissionDenied, "{url}");
    }
    let gone = server.plain("t0");
    drop(server);
    std::thread::sleep(Duration::from_millis(50));
    assert!(is_temporary(&try_open(gone)));
}

#[test]
fn redirects_are_checked() {
    let song = noise(1000);
    let (first, second) = (FakeServer::new(Vec::new()), FakeServer::new(song.clone()));
    let mut address = Address::new(first.plain("t0"));
    address.headers.push(("X-Secret".into(), "word".into()));
    let client = HttpClient::new();

    first.set(|b| b.redirect = Some(second.plain("t9")));
    assert!(client.get(&address, 10_000).unwrap().bytes == song);
    assert_eq!(first.requests()[0].header("x-secret"), Some("word"));
    assert_eq!(second.requests()[0].header("x-secret"), None);

    first.set(|b| b.redirect = Some("http://93.184.216.34/".into()));
    assert_eq!(client.get(&address, 10_000).err(), Some(NetError::Insecure));
    first.set(|b| b.redirect = Some("file:///C:/secret".into()));
    assert_eq!(client.get(&address, 10_000).err(), Some(NetError::BadAddress));
    let before = first.requests().len();
    first.set(|b| b.redirect = Some("/again".into()));
    assert_eq!(client.get(&address, 10_000).err(), Some(NetError::Redirect));
    assert_eq!(first.requests().len() - before, 5);
    // Within one server the headers stay.
    assert_eq!(first.requests().last().unwrap().header("x-secret"), Some("word"));
}

#[test]
fn names_of_this_computer_work_and_nothing_secret_is_shown() {
    let server = FakeServer::new(noise(10));
    let url = server.plain("hidden").replace("127.0.0.1", "localhost");
    let mut address = Address::new(url);
    address.headers.push(("X-Secret".into(), "hidden".into()));
    let client = HttpClient::new();
    assert_eq!(client.get(&address, 10).unwrap().bytes.len(), 10);
    assert_eq!(client.get(&address, 9).err(), Some(NetError::TooLarge));
    let source =
        HttpSource::open(&client, address.clone(), None, QUICK, never()).unwrap();
    assert!(!format!("{address:?} {client:?} {source:?}").contains("hidden"));
}

/// The engine asks for this.
#[test]
fn may_be_used_from_other_threads() {
    fn check<T: Send + Sync + 'static>() {}
    check::<HttpSource>();
    check::<HttpClient>();
}
