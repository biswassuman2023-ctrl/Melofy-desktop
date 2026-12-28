//! The thread that fetches a song for [`crate::HttpSource`].

use std::io::{ErrorKind, Read};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ureq::http::{Response, header};
use ureq::{Body, BodyReader};

use crate::client::{Limit, check_status, content_type, text};
use crate::source::{Failure, Shared};
use crate::{Address, HttpClient, NetError, Renew};

/// Pauses between attempts double from the first to the second value. The first is short because
/// a server that closed an idle connection accepts a new one at once.
const FIRST_PAUSE: Duration = Duration::from_millis(100);
const LONGEST_PAUSE: Duration = Duration::from_secs(2);
/// Bytes that are handed over at a time; small enough to notice a seek quickly.
const STEP: usize = 16 * 1024;

pub(crate) struct Fetcher {
    client: HttpClient,
    address: Address,
    renew: Option<Renew>,
    /// Set by a renewal and cleared by the first bytes after it, so that an address that is
    /// refused straight after its renewal is final instead of an endless loop.
    renewed: bool,
    patience: Duration,
    shared: Arc<Shared>,
    /// The one long answer of a server without ranges, and the position in it.
    stream: Option<(BodyReader<'static>, u64)>,
    retry_after: Option<Duration>,
}

/// What the server made of a request for a range.
struct Accepted {
    response: Response<Body>,
    /// The length of the song.
    total: Option<u64>,
    ranged: bool,
}

type Step<T> = Result<T, Failure>;

impl Fetcher {
    pub fn new(
        client: HttpClient,
        address: Address,
        renew: Option<Renew>,
        patience: Duration,
        shared: Arc<Shared>,
    ) -> Self {
        Self {
            client,
            address,
            renew,
            renewed: false,
            patience,
            shared,
            stream: None,
            retry_after: None,
        }
    }

    pub fn run(mut self) {
        let mut pause = FIRST_PAUSE;
        while let Some((from, stop)) = self.next_work() {
            let Err(failure) = self.fetch(from, stop) else {
                pause = FIRST_PAUSE;
                continue;
            };
            self.shared.update(|state| state.failure = Some(failure));
            if matches!(failure, Failure::Final(_)) {
                return;
            }
            let wait = self.retry_after.take().unwrap_or(pause);
            self.sleep(wait);
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }

    /// Waits until the reader needs something. `None` when the source was dropped.
    fn next_work(&self) -> Option<(u64, u64)> {
        let mut state = self.shared.lock();
        loop {
            if state.closed {
                return None;
            }
            if let Some(work) = state.wanted() {
                return Some(work);
            }
            // Every change wakes this thread; the time is only a safety net.
            state = self.shared.wait(state, Duration::from_secs(60));
        }
    }

    fn sleep(&self, time: Duration) {
        let until = Instant::now() + time;
        let mut state = self.shared.lock();
        while !state.closed {
            let Some(left) = until.checked_duration_since(Instant::now()) else { return };
            state = self.shared.wait(state, left);
        }
    }

    fn fetch(&mut self, from: u64, stop: u64) -> Step<()> {
        let opened = self.shared.lock().opened;
        match opened {
            Some((_, true)) => self.fetch_range(from, stop),
            Some((_, false)) => self.fetch_stream(from, stop),
            None => self.open(stop),
        }
    }

    /// The first request also finds out how long the song is and whether ranges work.
    fn open(&mut self, stop: u64) -> Step<()> {
        let Some(accepted) = self.request(0, stop, None)? else {
            // Status 416 for the very first byte: the song is empty.
            self.shared.update(|state| {
                state.end = Some(0);
                state.opened = Some((Some(0), true));
            });
            return Ok(());
        };
        let Accepted { response, total, ranged } = accepted;
        self.shared.update(|state| {
            state.end = total;
            state.opened = Some((total, ranged));
        });
        let reader = response.into_body().into_reader();
        if ranged {
            let stop = stop.min(total.unwrap_or(stop));
            self.copy_range(reader, 0, stop)
        } else {
            self.stream = Some((reader, 0));
            self.fetch_stream(0, stop)
        }
    }

    fn fetch_range(&mut self, from: u64, stop: u64) -> Step<()> {
        let length = self.shared.lock().end;
        match self.request(from, stop, length)? {
            Some(Accepted { response, ranged: true, .. }) => {
                self.copy_range(response.into_body().into_reader(), from, stop)
            }
            // The song is suddenly shorter, or the server no longer honours ranges. Going on
            // would play the wrong part.
            _ => Err(Failure::Final(ErrorKind::InvalidData)),
        }
    }

    /// Sends one request and checks everything except the bytes. `None` for status 416.
    fn request(&mut self, from: u64, stop: u64, length: Option<u64>) -> Step<Option<Accepted>> {
        if self.address.expires.is_some_and(|expires| expires <= Instant::now()) && !self.renewed {
            self.renew()?;
        }
        loop {
            let range = format!("bytes={from}-{}", stop - 1);
            let response = self
                .client
                .send(&self.address, Some(&range), Limit::EachRead(self.patience))
                .map_err(failure)?;
            let status = response.status().as_u16();
            // A page or an error message instead of sound: servers of the Subsonic family report
            // a refused key with status 200, and so do sign-in pages of public networks.
            let refused = matches!(status, 401 | 403 | 410)
                || response.status().is_success() && is_text(&response);
            if refused {
                if self.renew()? {
                    continue;
                }
                let status = if status == 410 { 410 } else { 403 };
                return Err(failure(NetError::Status(status)));
            }
            if status == 416 {
                return Ok(None);
            }
            if let Err(error) = check_status(&response) {
                if let NetError::Busy { retry_after } = error {
                    self.retry_after = retry_after;
                }
                return Err(failure(error));
            }
            let accepted = accept(response, from, stop)?;
            if length.is_some() && accepted.total != length {
                return Err(Failure::Final(ErrorKind::InvalidData));
            }
            return Ok(Some(accepted));
        }
    }

    /// True if there is a new address that is worth a try.
    fn renew(&mut self) -> Step<bool> {
        let Some(renew) = self.renew.as_ref().filter(|_| !self.renewed) else { return Ok(false) };
        self.address = renew().map_err(|e| of_kind(e.kind()))?;
        self.renewed = true;
        Ok(true)
    }

    fn copy_range(&mut self, mut reader: BodyReader<'static>, from: u64, stop: u64) -> Step<()> {
        let mut at = from;
        let mut buffer = [0; STEP];
        loop {
            let left = (stop - at).min(STEP as u64) as usize;
            // At the end one more read is made, which returns the connection for the next piece.
            let count = reader.read(&mut buffer[..left.max(1)]).map_err(broken)?;
            if left == 0 {
                return Ok(());
            }
            if count == 0 {
                // A server may send less than was asked for, but not nothing.
                return if at > from { Ok(()) } else { Err(broken(ErrorKind::UnexpectedEof.into())) };
            }
            if !self.hand_over(at, &buffer[..count]) {
                return Ok(());
            }
            at += count as u64;
        }
    }

    /// Continues the one long answer. After an error it starts again and skips what is known,
    /// because such a server offers nothing better.
    fn fetch_stream(&mut self, from: u64, stop: u64) -> Step<()> {
        let (mut reader, mut at) = match self.stream.take() {
            Some(stream) => stream,
            None => {
                let length = self.shared.lock().end;
                match self.request(0, u64::MAX, length)? {
                    Some(accepted) => (accepted.response.into_body().into_reader(), 0),
                    None => return Err(Failure::Final(ErrorKind::InvalidData)),
                }
            }
        };
        let mut buffer = [0; STEP];
        while at < stop {
            let boundary = if at < from { from } else { stop };
            let left = (boundary - at).min(STEP as u64) as usize;
            let count = reader.read(&mut buffer[..left]).map_err(broken)?;
            if count == 0 {
                let known = self.shared.lock().end;
                if at < from || known.is_some_and(|end| at < end) {
                    return Err(broken(ErrorKind::UnexpectedEof.into()));
                }
                self.shared.update(|state| state.end = Some(at));
                return Ok(());
            }
            if at >= from && !self.hand_over(at, &buffer[..count]) {
                return Ok(());
            }
            at += count as u64;
        }
        self.stream = Some((reader, at));
        Ok(())
    }

    /// False if the reader has moved and needs something else first.
    fn hand_over(&mut self, at: u64, bytes: &[u8]) -> bool {
        self.renewed = false;
        self.shared.update(|state| {
            let expected = !state.closed && state.wanted().is_some_and(|(from, _)| from == at);
            if expected {
                state.append(at, bytes);
            }
            expected
        })
    }
}

fn accept(response: Response<Body>, from: u64, stop: u64) -> Step<Accepted> {
    let wrong = Failure::Final(ErrorKind::InvalidData);
    match response.status().as_u16() {
        206 => {
            let range = text(response.headers(), header::CONTENT_RANGE).and_then(content_range);
            let (first, last, total) = range.ok_or(wrong)?;
            if first != from || last < first || last >= stop || last >= total {
                return Err(wrong);
            }
            Ok(Accepted { response, total: Some(total), ranged: true })
        }
        200 => {
            let total = response.body().content_length();
            Ok(Accepted { response, total, ranged: false })
        }
        _ => Err(wrong),
    }
}

/// `bytes 0-99/1234`. An unknown total (`*`) is refused: without it a cut file cannot be noticed.
fn content_range(value: &str) -> Option<(u64, u64, u64)> {
    let (range, total) = value.trim().strip_prefix("bytes ")?.split_once('/')?;
    let (first, last) = range.split_once('-')?;
    Some((first.trim().parse().ok()?, last.trim().parse().ok()?, total.trim().parse().ok()?))
}

fn is_text(response: &Response<Body>) -> bool {
    content_type(response).is_some_and(|kind| {
        kind.starts_with("text/") || kind.ends_with("json") || kind.ends_with("xml")
    })
}

fn failure(error: NetError) -> Failure {
    of_kind(error.io_kind())
}

fn of_kind(kind: ErrorKind) -> Failure {
    match kind {
        ErrorKind::NotFound | ErrorKind::PermissionDenied | ErrorKind::InvalidData => {
            Failure::Final(kind)
        }
        ErrorKind::NotConnected | ErrorKind::ConnectionReset => Failure::Temporary(kind),
        _ => Failure::Temporary(ErrorKind::TimedOut),
    }
}

/// An answer that ended too early.
fn broken(error: std::io::Error) -> Failure {
    // `ureq` hides its own errors, such as time limits, inside of `io::Error`.
    Failure::Temporary(match NetError::from(ureq::Error::from(error)) {
        NetError::TimedOut => ErrorKind::TimedOut,
        _ => ErrorKind::ConnectionReset,
    })
}
