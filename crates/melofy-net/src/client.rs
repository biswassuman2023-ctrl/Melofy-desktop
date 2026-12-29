use std::io::Read;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ureq::config::Config;
use ureq::http::{HeaderMap, Response, StatusCode, header};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::transport::DefaultConnector;
use ureq::{Agent, Body};

use crate::guard::{self, GuardedResolver};
use crate::{Address, NetError};

/// A reachable server answers a connection within a few round trips; five seconds also covers a
/// disk that has to spin up on a small home server.
pub(crate) const CONNECT: Duration = Duration::from_secs(5);
/// For a complete answer of a server's interface, which a person is waiting for.
const WHOLE_CALL: Duration = Duration::from_secs(20);
/// http to https, a moved path and a trailing slash can come together. More looks like a loop.
const MAX_REDIRECTS: usize = 4;
/// Longer waits are not useful to a player, and a hostile number must not overflow anything.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// Shared by all providers. Clones use the same connections.
#[derive(Clone, Debug)]
pub struct HttpClient {
    agent: Agent,
}

/// A complete, successful answer.
pub struct Answer {
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

impl Default for HttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClient {
    pub fn new() -> Self {
        // The certificates of Windows, so that a home server's own certificate works as soon as
        // the user has installed it there.
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let config = Config::builder()
            .tls_config(tls)
            // Redirects are followed in `send`, where each target is checked.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            // Prototype: no proxy. One from the environment would get around the address check.
            .proxy(None)
            .user_agent(concat!("Melofy/", env!("CARGO_PKG_VERSION")))
            .timeout_resolve(Some(CONNECT))
            .timeout_connect(Some(CONNECT))
            .timeout_send_request(Some(CONNECT))
            .build();
        let agent = Agent::with_parts(config, DefaultConnector::default(), GuardedResolver::default());
        Self { agent }
    }

    /// Fetches a small answer completely. More than `max_bytes` is [`NetError::TooLarge`].
    pub fn get(&self, address: &Address, max_bytes: usize) -> Result<Answer, NetError> {
        read(self.send(address, None, Limit::WholeCall(WHOLE_CALL))?, max_bytes)
    }

    /// Fetches a file of any size up to `most` bytes, piece by piece. `arrived` hears after each piece
    /// how many bytes there are, and ends the download by returning false.
    pub fn download(
        &self,
        address: &Address,
        most: u64,
        to: &mut dyn std::io::Write,
        arrived: &mut dyn FnMut(u64) -> bool,
    ) -> Result<u64, NetError> {
        let mut response = self.send(address, None, Limit::EachRead(WHOLE_CALL))?;
        check_status(&response)?;
        let mut reader = response.body_mut().with_config().limit(most + 1).reader();
        let (mut piece, mut count) = (vec![0; 64 * 1024], 0);
        loop {
            let size = reader.read(&mut piece).map_err(|e| NetError::from(ureq::Error::from(e)))?;
            if size == 0 {
                return Ok(count);
            }
            count += size as u64;
            if count > most {
                return Err(NetError::TooLarge);
            }
            to.write_all(&piece[..size]).map_err(|_| NetError::TooLarge)?;
            if !arrived(count) {
                return Err(NetError::TimedOut);
            }
        }
    }

    /// Sends a small JSON document and fetches the answer completely. A redirect is an error,
    /// because the document was meant for this server only.
    pub fn post_json(&self, address: &Address, json: &[u8], max_bytes: usize) -> Result<Answer, NetError> {
        let url = guard::parse(&address.url)?;
        let mut request = self.agent.post(url.as_str()).header("Content-Type", "application/json");
        for (name, value) in &address.headers {
            request = request.header(name, value);
        }
        read(request.config().timeout_global(Some(WHOLE_CALL)).build().send(json)?, max_bytes)
    }

    /// Sends the fields of a form. A redirect is an error, as with [`Self::post_json`].
    pub fn post_form(&self, address: &Address, fields: &[(&str, &str)], max_bytes: usize) -> Result<Answer, NetError> {
        let url = guard::parse(&address.url)?;
        let form = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        let mut request = self.agent.post(url.as_str()).header("Content-Type", "application/x-www-form-urlencoded");
        for (name, value) in &address.headers {
            request = request.header(name, value);
        }
        read(request.config().timeout_global(Some(WHOLE_CALL)).build().send(form.as_bytes())?, max_bytes)
    }

    /// Sends a GET request, following a few redirects, and returns whatever status comes back.
    pub(crate) fn send(
        &self,
        address: &Address,
        range: Option<&str>,
        limit: Limit,
    ) -> Result<Response<Body>, NetError> {
        let mut url = guard::parse(&address.url)?;
        let mut headers = address.headers.as_slice();
        for _ in 0..=MAX_REDIRECTS {
            let mut request = self.agent.get(url.as_str());
            for (name, value) in headers {
                request = request.header(name, value);
            }
            if let Some(range) = range {
                // Ranges must count the bytes of the file, not of a compressed form of it.
                request = request.header("Range", range).header("Accept-Encoding", "identity");
            }
            let config = request.config();
            let request = match limit {
                Limit::WholeCall(time) => config.timeout_global(Some(time)).build(),
                Limit::EachRead(time) => config.timeout_recv_response(Some(time)).timeout_per_read(Some(time)).build(),
            };
            let response = request.call()?;
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                return Ok(response);
            }
            let target = text(response.headers(), header::LOCATION).ok_or(NetError::Malformed)?;
            let next = url.join(target).map_err(|_| NetError::Redirect)?;
            guard::check(&next)?;
            if url.scheme() == "https" && next.scheme() != "https" {
                return Err(NetError::Redirect);
            }
            if next.origin() != url.origin() {
                // Any header may be a credential, and it was meant for the first server only.
                headers = &[];
            }
            url = next;
        }
        Err(NetError::Redirect)
    }
}

fn read(mut response: Response<Body>, max_bytes: usize) -> Result<Answer, NetError> {
    check_status(&response)?;
    let limit = max_bytes as u64;
    if response.body().content_length().is_some_and(|length| length > limit) {
        return Err(NetError::TooLarge);
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| NetError::from(ureq::Error::from(e)))?;
    if bytes.len() > max_bytes {
        return Err(NetError::TooLarge);
    }
    Ok(Answer { content_type: content_type(&response), bytes })
}

#[derive(Clone, Copy)]
pub(crate) enum Limit {
    WholeCall(Duration),
    /// For songs, whose total time depends on how fast they are read.
    EachRead(Duration),
}

pub(crate) fn check_status(response: &Response<Body>) -> Result<(), NetError> {
    match response.status() {
        status if status.is_success() => Ok(()),
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => Err(NetError::Busy {
            retry_after: text(response.headers(), header::RETRY_AFTER)
                .and_then(|value| retry_after(value, SystemTime::now())),
        }),
        status => Err(NetError::Status(status.as_u16())),
    }
}

pub(crate) fn text(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name)?.to_str().ok()
}

pub(crate) fn content_type(response: &Response<Body>) -> Option<String> {
    let value = text(response.headers(), header::CONTENT_TYPE)?;
    Some(value.split(';').next()?.trim().to_ascii_lowercase())
}

/// Seconds, or a date like `Sun, 06 Nov 1994 08:49:37 GMT` (RFC 9110, sections 5.6.7 and 10.2.3).
fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    let wait = match value.parse::<u64>() {
        Ok(seconds) => Duration::from_secs(seconds),
        Err(_) => {
            let then = UNIX_EPOCH + Duration::from_secs(http_date(value)?);
            then.duration_since(now).unwrap_or_default()
        }
    };
    Some(wait.min(MAX_RETRY_AFTER))
}

/// Seconds since 1970. The two obsolete forms of dates are not supported.
fn http_date(value: &str) -> Option<u64> {
    const MONTHS: &str = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let parts: Vec<&str> = value.split_once(", ")?.1.split([' ', ':']).collect();
    let [day, month, year, hour, minute, second, "GMT"] = parts[..] else { return None };
    let number = |text: &str, max: u64| text.parse::<u64>().ok().filter(|n| *n <= max);
    let month = MONTHS.as_bytes().chunks(3).position(|m| m == month.as_bytes())?;
    let (day, year) = (number(day, 31)?.checked_sub(1)?, number(year, 9999)?.checked_sub(1970)?);
    let year = year + 1970;
    let leap = |y: u64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days_before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][month];
    let mut days = days_before + day + u64::from(month > 1 && leap(year));
    days += (1970..year).map(|y| 365 + u64::from(leap(y))).sum::<u64>();
    Some(days * 86_400 + number(hour, 23)? * 3600 + number(minute, 59)? * 60 + number(second, 60)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_forms() {
        let now = UNIX_EPOCH + Duration::from_secs(784_111_777 - 30);
        let parse = |value| retry_after(value, now);
        assert_eq!(parse("120"), Some(Duration::from_secs(120)));
        // The example of RFC 9110: 784111777 seconds since 1970.
        assert_eq!(parse("Sun, 06 Nov 1994 08:49:37 GMT"), Some(Duration::from_secs(30)));
        assert_eq!(parse("Thu, 01 Jan 1970 00:00:00 GMT"), Some(Duration::ZERO));
        assert_eq!(parse("99999999999999999"), Some(MAX_RETRY_AFTER));
        assert_eq!(http_date("Thu, 29 Feb 2024 00:00:00 GMT"), Some(1_709_164_800));
        for bad in ["", "-1", "soon", "99999999999999999999999", "Sun, 00 Nov 1994 08:49:37 GMT"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
