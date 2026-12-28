//! One suite for every provider. The third provider exists only in this file: that it passes
//! shows that a new source needs no change anywhere else.

mod common;

use std::io::SeekFrom;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::server::{FakeServer, KEY};
use common::{TempFolder, id3, open_handle, png, read_patiently, wav};
use melofy_net::HttpClient;
use melofy_provider_api::{
    Capabilities, Capability, Container, Health, HttpAddress, HttpMedia, Item, ItemId, ItemKind, LiveStream,
    MediaHandle, MediaLocation, Provider, ProviderError, ProviderInfo, Renew,
};
use melofy_providers::{Auth, LocalFolder, OpenSubsonic, Secret, ServerConfig};

/// What the suite has to know about the test data of a provider.
struct Sample {
    track: ItemId,
    bytes: Vec<u8>,
    /// Finds at least two tracks, among them `track`.
    search: &'static str,
    /// Something that must never appear in debug output.
    secret: String,
}

fn check_contract(provider: &dyn Provider, sample: &Sample) {
    let info = provider.info();
    assert!(!info.id.is_empty() && !info.name.is_empty());
    assert_eq!(info, provider.info());
    assert_eq!(provider.health(), Health::Working);

    // Look-up: one answer for each ID, in order, unknown ones included.
    let unknown = ItemId::new("no-such-item");
    let found = provider.look_up(&[sample.track.clone(), unknown.clone(), sample.track.clone()]);
    assert_eq!(found.len(), 3);
    let track = found[0].clone().unwrap();
    assert_eq!((&track.id, track.kind), (&sample.track, ItemKind::Track));
    assert!(!track.title.is_empty());
    assert_eq!(found[1], Err(ProviderError::NotFound));
    assert_eq!(found[2].as_ref(), Ok(&track));
    assert!(provider.look_up(&[]).is_empty());

    // Opening, also with IDs that belong to nobody.
    let long = "x".repeat(100_000);
    for id in ["no-such-item", "", "..", "/", ":", "song:", "song:/../x", "a\0b", "\u{202E}", &long] {
        let error = provider.open(&ItemId::new(id)).unwrap_err();
        assert_eq!(error, ProviderError::NotFound, "{id:.20}");
    }
    let handle = provider.open(&sample.track).unwrap();
    assert_eq!(handle.container, Some(Container::Wav));
    assert_eq!(handle.length, Some(sample.bytes.len() as u64));
    let shown = format!("{handle:?} {:?}", handle.location);
    assert!(!shown.contains(&sample.secret), "{shown}");
    let seekable = handle.seekable;
    let mut song = open_handle(handle).unwrap();
    assert!(read_patiently(&mut song).unwrap() == sample.bytes, "different bytes");
    if seekable {
        let middle = sample.bytes.len() / 2;
        song.seek(SeekFrom::Start(middle as u64)).unwrap();
        assert!(read_patiently(&mut song).unwrap() == sample.bytes[middle..]);
    }

    check_search(provider, sample);
    check_browse(provider, sample);
    check_extras(provider, &track);

    // Calls may come from several threads.
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| provider.open(&sample.track).unwrap());
        }
    });
}

fn check_search(provider: &dyn Provider, sample: &Sample) {
    if !provider.info().capabilities.has(Capability::Search) {
        assert_eq!(provider.search(sample.search, 10), Err(ProviderError::Unsupported));
        return;
    }
    let found = provider.search(sample.search, 10).unwrap();
    assert!(found.len() >= 2 && found.iter().any(|item| item.id == sample.track));
    assert_eq!(provider.search(sample.search, 1).unwrap().len(), 1);
    assert_eq!(provider.search(sample.search, 0).unwrap(), []);
    assert_eq!(provider.search("zzz-nothing", 10).unwrap(), []);
    assert_eq!(provider.search("  ", 10).unwrap(), []);
}

fn check_browse(provider: &dyn Provider, sample: &Sample) {
    if !provider.info().capabilities.has(Capability::Browse) {
        assert_eq!(provider.list(None, 0, 10), Err(ProviderError::Unsupported));
        return;
    }
    // Page by page gives the same as all at once, and the track is reachable from the top.
    let everything = provider.list(None, 0, 100).unwrap();
    assert_eq!(everything.next, None);
    let mut pieces = Vec::new();
    let mut next = Some(0);
    while let Some(offset) = next {
        let page = provider.list(None, offset, 2).unwrap();
        assert!(page.items.len() <= 2);
        assert!(page.next.is_none_or(|n| n > offset));
        next = page.next;
        pieces.extend(page.items);
    }
    assert_eq!(pieces, everything.items);
    assert!(provider.list(None, 1_000, 10).unwrap().items.is_empty());

    let containers = everything.items.iter().filter(|item| item.kind != ItemKind::Track);
    let mut inside = containers.filter_map(|item| provider.list(Some(&item.id), 0, 100).ok()).flat_map(|p| p.items);
    assert!(inside.any(|item| item.id == sample.track));
    let unknown = provider.list(Some(&ItemId::new("no-such-item")), 0, 10);
    assert_eq!(unknown, Err(ProviderError::NotFound));
}

fn check_extras(provider: &dyn Provider, track: &Item) {
    let capabilities = provider.info().capabilities;
    if capabilities.has(Capability::Artwork) {
        let id = track.artwork.as_ref().unwrap();
        assert!(!provider.artwork(id, Some(200)).unwrap().bytes.is_empty());
        let unknown = provider.artwork(&ItemId::new("no-such-item"), None);
        assert_eq!(unknown, Err(ProviderError::NotFound));
    } else {
        assert_eq!(track.artwork, None);
        assert_eq!(provider.artwork(&track.id, None), Err(ProviderError::Unsupported));
    }
    if capabilities.has(Capability::Lyrics) {
        provider.lyrics(&track.id).unwrap();
        let unknown = provider.lyrics(&ItemId::new("no-such-item"));
        assert_eq!(unknown, Err(ProviderError::NotFound));
    } else {
        assert_eq!(provider.lyrics(&track.id), Err(ProviderError::Unsupported));
    }
}

#[test]
fn local_folder() {
    let folder = TempFolder::new();
    let tag = id3("Paper Boat", "Nobody Real", "Invented Album", "1", Some(&png(200)));
    let bytes = wav(300, &tag);
    folder.write("Album/01 Paper Boat.wav", &bytes);
    folder.write("Album/01 Paper Boat.lrc", b"[00:00.00]a boat of paper");
    folder.write("Album/02 Paper Boat again.wav", &wav(100, &[]));
    folder.write("Other/x.wav", &wav(100, &[]));
    folder.write("Third/y.wav", &wav(100, &[]));
    let provider = LocalFolder::new("pc", "This PC", &folder.0);
    let secret = folder.0.file_name().unwrap().to_str().unwrap().to_owned();
    let track = ItemId::new("Album/01 Paper Boat.wav");
    check_contract(&provider, &Sample { track, bytes, search: "paper", secret });
}

#[test]
fn opensubsonic() {
    let bytes = wav(20_000, &[]);
    let server = FakeServer::new(bytes.clone());
    let config = ServerConfig {
        id: "home".into(),
        name: "Home server".into(),
        address: server.base(),
        auth: Auth::ApiKey(Secret::new(KEY)),
    };
    let provider = OpenSubsonic::new(HttpClient::new(), config).unwrap();
    let track = ItemId::new("song:so-1");
    check_contract(&provider, &Sample { track, bytes, search: "Paper", secret: KEY.into() });
}

/// An invented shop that signs its addresses for a moment only, can search, and nothing else.
struct TicketShop {
    info: ProviderInfo,
    server: Arc<FakeServer>,
}

impl TicketShop {
    fn track(&self, id: &str) -> Item {
        Item {
            id: ItemId::new(id),
            kind: ItemKind::Track,
            title: format!("Ticket {id}"),
            artist: None,
            album: None,
            track_number: None,
            duration: None,
            artwork: None,
            explicit: false,
        }
    }
}

impl Provider for TicketShop {
    fn info(&self) -> &ProviderInfo {
        &self.info
    }
    fn health(&self) -> Health {
        Health::Working
    }
    fn look_up(&self, ids: &[ItemId]) -> Vec<Result<Item, ProviderError>> {
        ids.iter()
            .map(|id| match id.as_str() {
                known @ ("one" | "two") => Ok(self.track(known)),
                _ => Err(ProviderError::NotFound),
            })
            .collect()
    }
    fn open(&self, id: &ItemId) -> Result<MediaHandle, ProviderError> {
        self.look_up(std::slice::from_ref(id)).remove(0)?;
        let plain = self.server.plain("shop-secret");
        // Already expired, so that the transport has to renew it before the first request.
        let address = |expires| HttpAddress {
            url: plain.clone(),
            headers: vec![("X-Ticket".into(), "shop-secret".into())],
            expires: Some(expires),
        };
        let first = address(Instant::now());
        let later = address(Instant::now() + Duration::from_secs(60));
        let renew: Renew = Arc::new(move || Ok(later.clone()));
        Ok(MediaHandle {
            location: MediaLocation::Http(HttpMedia { address: first, renew: Some(renew) }),
            container: Some(Container::Wav),
            length: Some(wav(500, &[]).len() as u64),
            seekable: true,
            gain: None,
        })
    }
    fn search(&self, text: &str, limit: usize) -> Result<Vec<Item>, ProviderError> {
        let known = ["one", "two"].into_iter().filter(|_| text == "ticket").take(limit);
        Ok(known.map(|id| self.track(id)).collect())
    }
}

#[test]
fn invented_provider() {
    let bytes = wav(500, &[]);
    let info = ProviderInfo {
        id: "shop".into(),
        name: "Ticket shop".into(),
        capabilities: Capabilities::NONE.with(Capability::Search),
    };
    let shop = TicketShop { info, server: Arc::new(FakeServer::new(bytes.clone())) };
    let secret = "shop-secret".to_owned();
    check_contract(&shop, &Sample { track: ItemId::new("one"), bytes, search: "ticket", secret });
    let live = MediaLocation::Live(LiveStream {
        address: HttpAddress { url: "http://127.0.0.1/shop-secret".into(), headers: Vec::new(), expires: None },
    });
    assert!(!format!("{live:?}").contains("secret"));
}
