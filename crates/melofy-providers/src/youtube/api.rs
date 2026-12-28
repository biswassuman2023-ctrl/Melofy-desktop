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
}

/// Where a list goes on. The older kind travels in the address, the newer one in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum More {
    InAddress(String),
    InDocument(String),
}

impl Api {
    pub fn new(client: HttpClient, service: &str) -> Self {
        Self { client, service: service.trim_end_matches('/').to_owned() }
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
        let json = document.to_string();
        let answer = self.client.post_json(&address, json.as_bytes(), MAX_ANSWER).map_err(reason)?;
        serde_json::from_slice(&answer.bytes).map_err(|_| ProviderError::Unsupported)
    }
}
