//! Plain HTTP only to this computer and the home network.

use std::io::ErrorKind;
use std::net::IpAddr;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;
use url::{Host, Url};

use crate::NetError;

/// Loopback, private (RFC 1918, RFC 4193) and link-local addresses.
pub(crate) fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(ip) => is_local(ip.into()),
            None => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        },
    }
}

/// Checks what can be known without looking up the name.
pub(crate) fn parse(address: &str) -> Result<Url, NetError> {
    let url = Url::parse(address).map_err(|_| NetError::BadAddress)?;
    check(&url)?;
    Ok(url)
}

pub(crate) fn check(url: &Url) -> Result<(), NetError> {
    // A password inside an address would end up in places that treat addresses as harmless.
    if !url.username().is_empty() || url.password().is_some() {
        return Err(NetError::BadAddress);
    }
    let ip = match url.host().ok_or(NetError::BadAddress)? {
        Host::Ipv4(ip) => Some(IpAddr::V4(ip)),
        Host::Ipv6(ip) => Some(IpAddr::V6(ip)),
        Host::Domain(_) => None,
    };
    match (url.scheme(), ip) {
        ("https", _) => Ok(()),
        ("http", Some(ip)) if !is_local(ip) => Err(NetError::Insecure),
        ("http", _) => Ok(()),
        _ => Err(NetError::BadAddress),
    }
}

/// Looks up names and, for plain HTTP, keeps only local addresses. Doing it here means that the
/// address that was checked is the one that is connected to.
#[derive(Debug, Default)]
pub(crate) struct GuardedResolver(DefaultResolver);

impl Resolver for GuardedResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        if uri.scheme_str() == Some("https") {
            return Ok(found);
        }
        let mut local = self.empty();
        // IPv4 first: many home servers listen there only, and Windows needs about two seconds to
        // give up on the IPv6 address of `localhost`.
        for v4 in [true, false] {
            for address in found.iter().filter(|a| a.is_ipv4() == v4 && is_local(a.ip())) {
                local.push(*address);
            }
        }
        if local.is_empty() {
            return Err(ureq::Error::Io(ErrorKind::PermissionDenied.into()));
        }
        Ok(local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_is_local_only() {
        for ok in [
            "http://127.0.0.1:4533/rest",
            "http://192.168.1.5",
            "http://10.0.0.1",
            "http://172.16.0.1",
            "http://169.254.3.4",
            "http://[::1]:80",
            "http://[fe80::1]",
            "http://[fd00::1]",
            "http://[::ffff:192.168.0.1]",
            "https://93.184.216.34",
            "https://music.example",
        ] {
            assert!(parse(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://93.184.216.34",
            "http://172.32.0.1",
            "http://0.0.0.0",
            "http://1572395042",
            "http://[2001:db8::1]",
            "http://[::ffff:8.8.8.8]",
            "ftp://127.0.0.1",
            "file:///C:/Windows/win.ini",
            "https://name:word@music.example",
            "no address",
            "",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
