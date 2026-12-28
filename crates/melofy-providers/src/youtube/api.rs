use std::sync::{Mutex, PoisonError};

use melofy_net::{Address, HttpClient};
use melofy_provider_api::ProviderError;
use serde_json::{Value, json};
use url::form_urlencoded::byte_serialize;

use crate::reason::reason;

pub const SERVICE: &str = "https://music.youtube.com/youtubei/v1";
/// The page that YouTube Music's own web player reports. An old one works for a long time.
const CLIENT: &str = "WEB_REMIX";
const CLIENT_VERSION: &str = "1.20260707.12.00";
/// The largest seen, an artist's page, has about 1 MB.
const MAX_ANSWER: usize = 16 * 1024 * 1024;

/// Speaks InnerTube, the interface behind YouTube Music's web page. It has no documentation and no
/// promise to stay as it is.
pub struct Api {
    pub client: HttpClient,
    service: String,
    player: String,
    /// The anonymous number that YouTube gives out with its first answer and expects back.
    visitor: Mutex<Option<String>>,
}

/// Where a list goes on. The older kind travels in the address, the newer one in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum More {
    InAddress(String),
    InDocument(String),
}

impl Api {
    pub fn new(client: HttpClient, service: &str, player: &str) -> Self {
        let service = service.trim_end_matches('/').to_owned();
        Self { client, service, player: player.to_owned(), visitor: Mutex::default() }
    }

    pub fn visitor(&self) -> Result<String, ProviderError> {
        let known = || self.visitor.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(visitor) = known() {
            return Ok(visitor);
        }
        // Any answer brings one, and suggestions for nothing are the smallest.
        self.call("music/get_search_suggestions", json!({ "input": "" }))?;
        known().ok_or(ProviderError::Unsupported)
    }

    /// Asks where the audio of a song lies.
    pub fn player(&self, document: &Value, headers: &[(&str, &str)]) -> Result<Value, ProviderError> {
        let mut address = Address::new(format!("{}?prettyPrint=false", self.player));
        address.headers = headers.iter().map(|(name, value)| ((*name).into(), (*value).into())).collect();
        self.post(&address, document)
    }

    /// `document` must be an object.
    pub fn call(&self, method: &str, mut document: Value) -> Result<Value, ProviderError> {
        document["context"] =
            json!({ "client": { "clientName": CLIENT, "clientVersion": CLIENT_VERSION, "hl": "en" } });
        self.send(format!("{}/{method}?prettyPrint=false", self.service), &document)
    }

    pub fn more(&self, method: &str, more: &More) -> Result<Value, ProviderError> {
        match more {
            More::InDocument(token) => self.call(method, json!({ "continuation": token })),
            More::InAddress(token) => {
                let token: String = byte_serialize(token.as_bytes()).collect();
                self.call(&format!("{method}?ctoken={token}&continuation={token}&type=next"), json!({}))
            }
        }
    }

    fn send(&self, url: String, document: &Value) -> Result<Value, ProviderError> {
        // `more` has already begun the parameters.
        let url = match url.split_once('?') {
            Some((method, parameters)) => format!("{method}?{}", parameters.replace('?', "&")),
            None => url,
        };
        let mut address = Address::new(url);
        address.headers = vec![("Origin".into(), "https://music.youtube.com".into())];
        let answer = self.post(&address, document)?;
        if let Some(visitor) = answer["responseContext"]["visitorData"].as_str().filter(|v| is_token(v)) {
            // The first one stays, as in a browser.
            self.visitor.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| visitor.into());
        }
        Ok(answer)
    }

    fn post(&self, address: &Address, document: &Value) -> Result<Value, ProviderError> {
        let json = document.to_string();
        let answer = self.client.post_json(address, json.as_bytes(), MAX_ANSWER).map_err(reason)?;
        serde_json::from_slice(&answer.bytes).map_err(|_| ProviderError::Unsupported)
    }
}

/// Goes into a header, so nothing but plain signs is taken.
fn is_token(text: &str) -> bool {
    (1..=1024).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_=%.".contains(&b))
}
