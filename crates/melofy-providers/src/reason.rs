use melofy_net::NetError;
use melofy_provider_api::ProviderError;

pub(crate) fn reason(error: NetError) -> ProviderError {
    match error {
        NetError::Busy { retry_after } => ProviderError::Busy { retry_after },
        NetError::Status(401) => ProviderError::NeedsSignIn,
        NetError::Status(403) | NetError::Insecure => ProviderError::NotPermitted,
        NetError::Status(404 | 410) => ProviderError::NotFound,
        NetError::Status(500..=599) | NetError::Offline | NetError::TimedOut | NetError::Tls | NetError::Redirect => {
            ProviderError::Offline
        }
        NetError::BadAddress | NetError::Malformed | NetError::TooLarge | NetError::Status(_) => {
            ProviderError::Unsupported
        }
    }
}
