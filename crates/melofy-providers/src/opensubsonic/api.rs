//! Requests to an OpenSubsonic server: signing in, sending, and understanding failures.

use std::fmt;

use md5::{Digest, Md5};
use melofy_net::{Address, Answer, HttpClient, NetError};
use melofy_provider_api::ProviderError;
use url::Url;

use super::json::{Envelope, Response, Status};

/// The last version of the original protocol, which OpenSubsonic builds on.
const PROTOCOL: &str = "1.16.1";
/// 500 songs need about 0.5 MB. The rest is reserve for servers with long texts.
const MAX_JSON: usize = 4 * 1024 * 1024;

/// A password or key. It has no way to print itself.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[derive(Clone, Debug)]
pub enum Auth {
    /// Preferred: it can be taken back on the server without changing the password.
    ApiKey(Secret),
    /// For servers without keys. Only a salted hash of the password is sent.
    Token { user: String, password: Secret },
}

pub struct Api {
    client: HttpClient,
    /// Ends with `/rest/`.
    base: Url,
    auth: Auth,
}

impl Api {
    pub fn new(client: HttpClient, base: &str, auth: Auth) -> Result<Self, ProviderError> {
        let mut base = Url::parse(base).map_err(|_| ProviderError::Unsupported)?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(ProviderError::Unsupported);
        }
        base.set_query(None);
        base.set_fragment(None);
        base.path_segments_mut()
            .map_err(|()| ProviderError::Unsupported)?
            .pop_if_empty()
            .extend(["rest", ""]);
        Ok(Self { client, base, auth })
    }

    /// An address that contains the sign-in. The specification offers no header for it, so the
    /// address itself is a secret from here on.
    pub fn address(
        &self,
        method: &str,
        parameters: &[(&str, &str)],
    ) -> Result<Address, ProviderError> {
        let mut url = self.plain_url(method)?;
        {
            let mut query = url.query_pairs_mut();
            match &self.auth {
                // The specification forbids sending the user name together with a key.
                Auth::ApiKey(key) => {
                    query.append_pair("apiKey", &key.0);
                }
                Auth::Token { user, password } => {
                    let salt = salt()?;
                    let token = Md5::digest(format!("{}{salt}", password.0));
                    query.append_pair("u", user);
                    query.append_pair("t", &hex(&token)).append_pair("s", &salt);
                }
            }
            query.extend_pairs(parameters);
        }
        Ok(Address::new(url))
    }

    fn plain_url(&self, method: &str) -> Result<Url, ProviderError> {
        let mut url = self.base.join(method).map_err(|_| ProviderError::Unsupported)?;
        url.query_pairs_mut()
            .append_pair("v", PROTOCOL)
            .append_pair("c", "Melofy")
            .append_pair("f", "json");
        Ok(url)
    }

    pub fn call(
        &self,
        method: &str,
        parameters: &[(&str, &str)],
    ) -> Result<Response, ProviderError> {
        self.fetch(&self.address(method, parameters)?)
    }

    /// Without the sign-in, for the one method that the specification makes public.
    pub fn call_public(&self, method: &str) -> Result<Response, ProviderError> {
        self.fetch(&Address::new(self.plain_url(method)?))
    }

    fn fetch(&self, address: &Address) -> Result<Response, ProviderError> {
        parse(&self.client.get(address, MAX_JSON).map_err(reason)?.bytes)
    }

    /// For methods that answer with bytes, and with JSON only if something went wrong.
    pub fn binary(
        &self,
        method: &str,
        parameters: &[(&str, &str)],
        limit: usize,
    ) -> Result<Vec<u8>, ProviderError> {
        let address = self.address(method, parameters)?;
        let Answer { content_type, bytes } = self.client.get(&address, limit).map_err(reason)?;
        if content_type.is_some_and(|kind| kind.ends_with("json")) {
            parse(&bytes)?;
            return Err(ProviderError::Unsupported);
        }
        Ok(bytes)
    }
}

/// `serde_json` stops at 128 levels by itself, so deep nesting cannot use up the stack.
fn parse(bytes: &[u8]) -> Result<Response, ProviderError> {
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|_| ProviderError::Unsupported)?;
    let response = envelope.response;
    match (&response.status, &response.error) {
        (Status::Ok, None) => Ok(response),
        (_, Some(error)) => Err(match error.code {
            // Wrong password or key, or a way to sign in that the server does not accept.
            40..=44 => ProviderError::NeedsSignIn,
            // Not allowed for this user; trial period over.
            50 | 60 => ProviderError::NotPermitted,
            70 => ProviderError::NotFound,
            _ => ProviderError::Unsupported,
        }),
        (Status::Failed, None) => Err(ProviderError::Unsupported),
    }
}

fn reason(error: NetError) -> ProviderError {
    match error {
        NetError::Busy { retry_after } => ProviderError::Busy { retry_after },
        NetError::Status(401) => ProviderError::NeedsSignIn,
        NetError::Status(403) | NetError::Insecure => ProviderError::NotPermitted,
        NetError::Status(404 | 410) => ProviderError::NotFound,
        NetError::Status(500..=599)
        | NetError::Offline
        | NetError::TimedOut
        | NetError::Tls
        | NetError::Redirect => ProviderError::Offline,
        NetError::BadAddress | NetError::Malformed | NetError::TooLarge | NetError::Status(_) => {
            ProviderError::Unsupported
        }
    }
}

/// 128 random bits, new for every request. The specification asks for at least six characters.
fn salt() -> Result<String, ProviderError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| ProviderError::Unsupported)?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example in the protocol's documentation: password `sesame`, salt `c19b2d`.
    #[test]
    fn token_example() {
        assert_eq!(hex(&Md5::digest("sesamec19b2d")), "26719a1196d2a940705a59634eb18eab");
    }

    #[test]
    fn base_address() {
        let auth = Auth::ApiKey(Secret::new("k"));
        for (base, expected) in [
            ("https://a.example", "https://a.example/rest/ping?"),
            ("https://a.example/music/", "https://a.example/music/rest/ping?"),
            ("https://a.example/music?x=1#y", "https://a.example/music/rest/ping?"),
        ] {
            let api = Api::new(HttpClient::new(), base, auth.clone()).unwrap();
            assert!(api.address("ping", &[]).unwrap().url.starts_with(expected), "{base}");
        }
        assert!(Api::new(HttpClient::new(), "file:///C:/", auth).is_err());
    }
}
