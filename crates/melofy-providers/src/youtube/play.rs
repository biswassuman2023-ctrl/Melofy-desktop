//! Where the audio of a song lies.
//!
//! YouTube Music's web page gets addresses that only its own script can use. The request here is
//! the one of YouTube's app for the Vision Pro: its answers name plain addresses of complete files.
//! It has to return the visitor ID that YouTube gave with an earlier answer.
//!
//! A refusal is final. That holds as well when the file server gives only the first megabyte of
//! every song, which means that YouTube wants proof of a genuine app. Nothing here tries another
//! identity, another kind of stream, another network route or an address
//! that has to be unscrambled first.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use melofy_net::Address;
use melofy_provider_api::{Container, ProviderError};
use serde_json::{Value, json};

use super::api::Api;

pub const PLAYER: &str = "https://www.youtube.com/youtubei/v1/player";
const AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const VERSION: &str = "1.02";
/// Opus with about 130 kbit/s, then AAC with 128 and with 48 kbit/s, by YouTube's numbers.
const FORMATS: [(u64, Container); 3] = [(251, Container::WebM), (140, Container::Mp4), (139, Container::Mp4)];
/// Addresses hold for six hours. Renewed a little early, a song never meets the moment itself.
const MARGIN: Duration = Duration::from_secs(5 * 60);
const SHORTEST: Duration = Duration::from_secs(60);
/// After "confirm you're not a bot" and after a song that was cut off, nothing is asked for this long.
const REST: Duration = Duration::from_secs(10 * 60);

/// Until when YouTube is left alone.
#[derive(Default)]
pub struct Rest(Mutex<Option<Instant>>);

impl Rest {
    fn left(&self) -> Option<Duration> {
        let until = (*self.0.lock().unwrap_or_else(PoisonError::into_inner))?;
        until.checked_duration_since(Instant::now())
    }

    pub fn begin(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + REST);
    }
}

pub struct Audio {
    pub address: Address,
    pub format: u64,
    pub container: Container,
    pub length: Option<u64>,
    pub gain: Option<f32>,
}

/// `format`: the same file again, for a new address in the middle of a song.
pub fn audio(api: &Api, rest: &Rest, video: &str, format: Option<u64>) -> Result<Audio, ProviderError> {
    if let Some(left) = rest.left() {
        return Err(ProviderError::Busy { retry_after: Some(left) });
    }
    let visitor = api.visitor()?;
    let document = json!({
        "context": { "client": {
            "clientName": "VISIONOS", "clientVersion": VERSION, "userAgent": AGENT,
            "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
            "osName": "visionOS", "osVersion": "26.5.23O471",
            "hl": "en", "visitorData": visitor,
        } },
        "videoId": video, "contentCheckOk": true, "racyCheckOk": true,
    });
    let headers = [
        ("User-Agent", AGENT),
        ("X-YouTube-Client-Name", "101"),
        ("X-YouTube-Client-Version", VERSION),
        ("X-Goog-Visitor-Id", &visitor),
        ("Origin", "https://www.youtube.com"),
    ];
    let answer = api.player(&document, &headers)?;
    if let Some(error) = refusal(&answer["playabilityStatus"]) {
        if matches!(error, ProviderError::Busy { .. }) {
            rest.begin();
        }
        return Err(error);
    }
    let mut audio = pick(&answer["streamingData"], format).ok_or(ProviderError::Unsupported)?;
    audio.gain = audio.gain.or_else(|| gain(&answer["playerConfig"]["audioConfig"]));
    Ok(audio)
}

/// YouTube states how much louder the song is than its own target, which is the same -14 LUFS.
/// It stands with each format, and in some answers with the whole song.
fn gain(place: &Value) -> Option<f32> {
    let above = place["loudnessDb"].as_f64()?;
    Some(-above as f32).filter(|gain| gain.is_finite())
}

fn refusal(status: &Value) -> Option<ProviderError> {
    let reason = status["reason"].as_str().unwrap_or_default().to_lowercase();
    Some(match status["status"].as_str() {
        Some("OK") => return None,
        Some("LOGIN_REQUIRED") if reason.contains("bot") => ProviderError::Busy { retry_after: Some(REST) },
        Some("LOGIN_REQUIRED") => ProviderError::NeedsSignIn,
        Some("ERROR") => ProviderError::NotFound,
        Some(_) => ProviderError::NotPermitted,
        None => ProviderError::Unsupported,
    })
}

fn pick(data: &Value, format: Option<u64>) -> Option<Audio> {
    let all = data["adaptiveFormats"].as_array()?;
    let lifetime = data["expiresInSeconds"].as_str().and_then(|s| s.parse().ok()).map(Duration::from_secs);
    let expires = lifetime.map(|time| Instant::now() + time.min(REST * 144).saturating_sub(MARGIN).max(SHORTEST));
    FORMATS.iter().filter(|(number, _)| format.is_none_or(|format| format == *number)).find_map(
        |(number, container)| {
            let same =
                || all.iter().filter(|entry| entry["itag"].as_u64() == Some(*number) && entry["url"].is_string());
            // Videos in several languages list a file for each; one of them is the default.
            let entry = same().find(|entry| entry["audioTrack"]["audioIsDefault"] == true).or_else(|| same().next())?;
            let mut address = Address::new(entry["url"].as_str()?);
            address.headers = vec![("User-Agent".into(), AGENT.into())];
            address.expires = expires;
            let length = entry["contentLength"].as_str().and_then(|n| n.parse().ok());
            Some(Audio { address, format: *number, container: *container, length, gain: gain(entry) })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_reason() {
        let of = |status: &str, reason: &str| refusal(&json!({ "status": status, "reason": reason }));
        assert_eq!(of("OK", ""), None);
        let bot = of("LOGIN_REQUIRED", "Sign in to confirm you’re not a bot");
        assert!(matches!(bot, Some(ProviderError::Busy { retry_after: Some(_) })));
        assert_eq!(of("LOGIN_REQUIRED", "Sign in to confirm your age"), Some(ProviderError::NeedsSignIn));
        assert_eq!(of("UNPLAYABLE", "Music Premium members only"), Some(ProviderError::NotPermitted));
        assert_eq!(of("ERROR", "This video is unavailable"), Some(ProviderError::NotFound));
        assert_eq!(refusal(&Value::Null), Some(ProviderError::Unsupported));
    }

    #[test]
    fn a_loud_song_is_turned_down() {
        assert_eq!(gain(&json!({ "loudnessDb": 5.25 })), Some(-5.25));
        assert_eq!(gain(&json!({})), None);
    }

    #[test]
    fn opus_first_in_the_language_of_the_video() {
        let entry = |itag: u64, url: &str, main: bool| {
            json!({ "itag": itag, "url": url, "contentLength": "5",
            "audioTrack": { "audioIsDefault": main } })
        };
        let data = json!({ "expiresInSeconds": "21540", "adaptiveFormats": [
            entry(140, "aac", true), entry(251, "dubbed", false), entry(251, "original", true),
            { "itag": 251, "signatureCipher": "s=x" }] });
        let found = pick(&data, None).unwrap();
        assert_eq!((found.address.url.as_str(), found.format, found.length), ("original", 251, Some(5)));
        assert!(found.address.expires.is_some());
        assert_eq!(pick(&data, Some(140)).unwrap().address.url, "aac");
        // An address that must be unscrambled first is none.
        let locked = json!({ "adaptiveFormats": [{ "itag": 251, "signatureCipher": "s=x" }] });
        assert!(pick(&locked, None).is_none());
    }
}
