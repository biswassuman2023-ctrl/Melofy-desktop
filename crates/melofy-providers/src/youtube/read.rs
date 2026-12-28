//! Finds songs, albums, artists and playlists in YouTube Music's answers.
//!
//! The answers describe a page, not data: rows of text pieces, some of them links. Rows look the
//! same on every page, so they are looked for by name wherever they are. That also survives most
//! rearrangements of the pages.

use std::time::Duration;

use melofy_content::text::clean;
use melofy_provider_api::{Item, ItemId, ItemKind};
use serde_json::Value;

use super::api::More;

pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
}

const ROWS: [&str; 4] = [
    "musicResponsiveListItemRenderer",
    "musicTwoRowItemRenderer",
    "musicCardShelfRenderer",
    "playlistPanelVideoRenderer",
];
const HEADERS: [&str; 4] = [
    "musicResponsiveHeaderRenderer",
    "musicImmersiveHeaderRenderer",
    "musicVisualHeaderRenderer",
    "musicHeaderRenderer",
];
const SEPARATOR: &str = "•";

/// Titled rows of a home or artist page, without empty ones.
pub fn shelves(page: &Value) -> Vec<Shelf> {
    let mut found = Vec::new();
    visit(page, &["musicCarouselShelfRenderer", "musicShelfRenderer"], &mut |_, shelf| {
        let header = &shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"];
        let title = text(header).or_else(|| text(&shelf["title"]));
        let items = items(shelf);
        if let (Some(title), false) = (title, items.is_empty()) {
            found.push(Shelf { title, items });
        }
    });
    found
}

/// Completed searches, each once.
pub fn suggestions(answer: &Value) -> Vec<String> {
    let mut found = Vec::new();
    visit(answer, &["searchSuggestionRenderer"], &mut |_, line| {
        let words = text(&line["suggestion"]).and_then(|words| clean(&words));
        if let Some(words) = words.filter(|words| !found.contains(words)) {
            found.push(words);
        }
    });
    found
}

/// All rows that lead to something Melofy knows, each once, in the order of the page.
pub fn items(page: &Value) -> Vec<Item> {
    let mut found: Vec<Item> = Vec::new();
    let mut known = std::collections::HashSet::new();
    visit(page, &ROWS, &mut |name, row| {
        if let Some(item) = item(name, row)
            && known.insert(item.id.clone())
        {
            found.push(item);
        }
        // The card with the best result also holds ordinary rows.
        if name == "musicCardShelfRenderer" {
            for item in items(&row["contents"]) {
                if known.insert(item.id.clone()) {
                    found.push(item);
                }
            }
        }
    });
    found
}

/// Rows of one album, playlist or radio, where the same song may come twice.
pub fn tracks(page: &Value) -> Vec<Item> {
    let mut found = Vec::new();
    let mut take = |name: &str, row: &Value| found.extend(item(name, row).filter(|i| i.kind == ItemKind::Track));
    let mut lists = 0;
    let names = ["musicPlaylistShelfRenderer", "musicShelfRenderer", "playlistPanelRenderer", "continuationItems"];
    // Only the first list: others below it are recommendations.
    visit(page, &names, &mut |_, list| {
        lists += 1;
        if lists == 1 {
            visit(list, &ROWS, &mut take);
        }
    });
    found
}

pub fn more(page: &Value) -> Option<More> {
    let mut found = None;
    visit(page, &["continuationItemRenderer", "nextContinuationData"], &mut |name, value| {
        let token = match name {
            "nextContinuationData" => value["continuation"].as_str().map(|t| More::InAddress(t.into())),
            _ => first(value, "token").and_then(Value::as_str).map(|t| More::InDocument(t.into())),
        };
        // A page that has both kinds means the same place with both.
        if name == "continuationItemRenderer" || found.is_none() {
            found = token.or(found.take());
        }
    });
    found
}

/// What the top of the page says about the album, artist or playlist itself.
pub fn header(page: &Value, id: &ItemId, kind: ItemKind) -> Option<Item> {
    let mut found = None;
    visit(page, &HEADERS, &mut |_, header| {
        if found.is_none() {
            found = text(&header["title"]).map(|title| Item {
                id: id.clone(),
                kind,
                title,
                artist: text(&header["straplineTextOne"]).filter(|_| kind != ItemKind::Artist),
                album: None,
                track_number: None,
                duration: None,
                artwork: picture(&header["thumbnail"]),
                explicit: false,
            });
        }
    });
    found
}

fn item(name: &str, row: &Value) -> Option<Item> {
    let mut pieces = Vec::new();
    let (title, link, art) = match name {
        "musicResponsiveListItemRenderer" => {
            let column = |c: &Value| c["musicResponsiveListItemFlexColumnRenderer"]["text"].clone();
            let columns: Vec<Value> = row["flexColumns"].as_array()?.iter().map(column).collect();
            for column in columns.iter().skip(1) {
                split(column, &mut pieces);
            }
            for column in row["fixedColumns"].as_array().into_iter().flatten() {
                split(&column["musicResponsiveListItemFixedColumnRenderer"]["text"], &mut pieces);
            }
            let title = columns.first()?.clone();
            let video = &row["playlistItemData"]["videoId"];
            let link = song(video).or_else(|| target(&title["runs"][0]["navigationEndpoint"]));
            (title, link.or_else(|| target(&row["navigationEndpoint"])), &row["thumbnail"])
        }
        "playlistPanelVideoRenderer" => {
            split(&row["longBylineText"], &mut pieces);
            split(&row["lengthText"], &mut pieces);
            (row["title"].clone(), song(&row["videoId"]), &row["thumbnail"])
        }
        _ => {
            split(&row["subtitle"], &mut pieces);
            let link = if row["onTap"].is_object() { &row["onTap"] } else { &row["navigationEndpoint"] };
            let art = if row["thumbnail"].is_object() { &row["thumbnail"] } else { &row["thumbnailRenderer"] };
            (row["title"].clone(), target(link), art)
        }
    };
    let (kind, id) = link?;
    let album = pieces.iter().find(|p| p.leads_to("MPRE")).map(|p| p.text.clone());
    let artist = pieces.iter().find(|p| p.leads_to("UC")).or_else(|| {
        // Artists without a page of their own are plain text.
        pieces.iter().find(|p| p.link.is_none() && !is_remark(&p.text))
    });
    Some(Item {
        id,
        kind,
        title: text(&title)?,
        artist: artist.filter(|_| kind != ItemKind::Artist).map(|p| p.text.clone()),
        album: album.filter(|_| kind == ItemKind::Track),
        track_number: text(&row["index"]).and_then(|n| n.parse().ok()).filter(|_| kind == ItemKind::Track),
        duration: pieces.iter().find_map(|p| duration(&p.text)).filter(|_| kind == ItemKind::Track),
        artwork: picture(art),
        explicit: is_explicit(row),
    })
}

fn is_explicit(row: &Value) -> bool {
    // Rows in lists and tiles on shelves have their badges in different places.
    let badges = [&row["badges"], &row["subtitleBadges"]];
    badges.into_iter().filter_map(Value::as_array).flatten().any(|badge| {
        badge["musicInlineBadgeRenderer"]["icon"]["iconType"].as_str().is_some_and(|icon| icon.contains("EXPLICIT"))
    })
}

/// Text between two dots, such as "A, B & C".
struct Piece {
    text: String,
    link: Option<String>,
}

impl Piece {
    fn leads_to(&self, prefix: &str) -> bool {
        self.link.as_deref().is_some_and(|link| link.starts_with(prefix))
    }
}

fn split(value: &Value, pieces: &mut Vec<Piece>) {
    let runs = value["runs"].as_array().map(Vec::as_slice).unwrap_or_default();
    for part in runs.split(|run| run["text"].as_str().is_some_and(|t| t.trim() == SEPARATOR)) {
        let text: String = part.iter().filter_map(|run| run["text"].as_str()).collect();
        let link = part.iter().find_map(|run| run["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str());
        pieces.extend(clean(&text).map(|text| Piece { text, link: link.map(Into::into) }));
    }
}

/// The kind of a row, a year, a length or a count, which stand beside the artist. Answers are
/// always asked for in English.
fn is_remark(text: &str) -> bool {
    let kinds = ["Song", "Video", "Album", "Single", "EP", "Artist", "Playlist", "Episode", "Podcast", "Profile"];
    let counts = ["plays", "views", "songs", "tracks", "subscribers", "monthly audience", "likes"];
    kinds.contains(&text)
        || duration(text).is_some()
        || (text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit()))
        || (text.starts_with(|c: char| c.is_ascii_digit()) && counts.iter().any(|count| text.ends_with(count)))
}

/// `3:46` or `1:02:03`.
fn duration(text: &str) -> Option<Duration> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts[1..].iter().any(|p| p.len() != 2) {
        return None;
    }
    let mut seconds = 0u64;
    for part in parts {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        seconds = seconds * 60 + part.parse::<u64>().ok()?;
    }
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

fn song(video: &Value) -> Option<(ItemKind, ItemId)> {
    let video = video.as_str().filter(|id| super::is_plain(id))?;
    Some((ItemKind::Track, ItemId::new(format!("song:{video}"))))
}

/// Podcasts, moods and other pages are left out.
fn target(link: &Value) -> Option<(ItemKind, ItemId)> {
    let Some(page) = link["browseEndpoint"]["browseId"].as_str().filter(|id| super::is_plain(id)) else {
        return song(&link["watchEndpoint"]["videoId"]);
    };
    let (kind, name) = match page {
        _ if page.starts_with("MPRE") => (ItemKind::Album, "album"),
        _ if page.starts_with("UC") => (ItemKind::Artist, "artist"),
        _ if page.starts_with("VL") => (ItemKind::Playlist, "playlist"),
        _ => return None,
    };
    Some((kind, ItemId::new(format!("{name}:{page}"))))
}

fn picture(value: &Value) -> Option<ItemId> {
    let list = first(value, "thumbnails")?.as_array()?;
    let largest = list.iter().max_by_key(|picture| picture["width"].as_u64())?;
    Some(ItemId::new(format!("cover:{}", largest["url"].as_str()?)))
}

/// Where the lyrics of a playing song stand, if it has any.
pub fn lyrics_page(about: &Value) -> Option<&str> {
    let mut page = None;
    visit(about, &["tabRenderer"], &mut |_, tab| {
        let id = tab["endpoint"]["browseEndpoint"]["browseId"].as_str();
        page = page.or(id.filter(|id| id.starts_with("MPLY")));
    });
    page
}

/// The lines, and "YouTube Music, Musixmatch" for the line below them.
pub fn lyrics(page: &Value) -> Option<(String, String)> {
    let shelf = first(page, "musicDescriptionShelfRenderer")?;
    let lines: String =
        shelf["description"]["runs"].as_array()?.iter().filter_map(|run| run["text"].as_str()).collect();
    let by = text(&shelf["footer"]).map(|footer| footer.trim_start_matches("Source: ").to_owned());
    let source = by.map_or("YouTube Music".into(), |by| format!("YouTube Music, {by}"));
    (!lines.trim().is_empty()).then_some((lines, source))
}

fn text(value: &Value) -> Option<String> {
    let runs = value["runs"].as_array()?;
    clean(&runs.iter().filter_map(|run| run["text"].as_str()).collect::<String>())
}

/// Calls `found` for every member with one of the names, and does not look inside those.
/// The JSON reader limits the depth.
fn visit<'a>(value: &'a Value, names: &[&str], found: &mut impl FnMut(&str, &'a Value)) {
    match value {
        Value::Array(list) => list.iter().for_each(|value| visit(value, names, found)),
        Value::Object(members) => {
            for (name, value) in members {
                if names.contains(&name.as_str()) {
                    found(name, value);
                } else {
                    visit(value, names, found);
                }
            }
        }
        _ => {}
    }
}

fn first<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    let mut result = None;
    visit(value, &[name], &mut |_, value| result = result.or(Some(value)));
    result
}
