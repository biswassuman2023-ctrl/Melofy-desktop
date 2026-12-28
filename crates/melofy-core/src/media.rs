//! From a provider's media handle to a source that the engine can read.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;

use melofy_engine::{Cancel, FileSource, Loudness, OpenSource, Source};
use melofy_net::{Address, HttpClient, HttpSource, SourceOptions};
use melofy_provider_api::{HttpAddress, MediaHandle, MediaLocation};

/// Makes the media of any provider playable.
pub fn opener(media: MediaHandle, client: HttpClient) -> Arc<OpenSource> {
    Arc::new(move |cancel: &Cancel| match &media.location {
        MediaLocation::File(path) => Ok(Box::new(FileSource::open(path)?) as Box<dyn Source>),
        MediaLocation::Http(http) => {
            let renew = http
                .renew
                .clone()
                .map(|renew| Arc::new(move || renew().map(address).map_err(io::Error::from)) as melofy_net::Renew);
            let cancel = cancel.clone();
            let source = HttpSource::open(
                &client,
                address(http.address.clone()),
                renew,
                SourceOptions::default(),
                Arc::new(move || cancel.is_cancelled()),
            )?;
            Ok(Box::new(Remote(source, media.gain)) as Box<dyn Source>)
        }
        MediaLocation::Live(_) => Err(io::ErrorKind::Unsupported.into()),
    })
}

fn address(a: HttpAddress) -> Address {
    Address { url: a.url, headers: a.headers, expires: a.expires }
}

/// With what the service says about the loudness.
struct Remote(HttpSource, Option<f32>);

impl Read for Remote {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for Remote {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

impl Source for Remote {
    fn byte_len(&self) -> Option<u64> {
        self.0.len()
    }

    fn is_seekable(&self) -> bool {
        self.0.is_seekable()
    }

    /// Never measured: that would load the song a second time.
    fn loudness(&self) -> Loudness {
        self.1.map_or(Loudness::Unknown, Loudness::Gain)
    }
}
