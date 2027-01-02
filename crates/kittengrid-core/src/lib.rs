//! Shared authentication, Git discovery and logging for Kittengrid clients.
//! Each application supplies its own OAuth identity and credential location.

mod authn;
mod credential_provider;
mod logging;
mod login;
pub mod management;
mod oauth;
pub mod repository;

#[cfg(test)]
mod tests;

pub use authn::{load_api_key, AuthError};
pub use logging::initialize_logger;
pub use login::{login, LoginOptions};

use std::path::Path;
use url::Url;

/// Borrow the application's settings without copying or logging its secrets.
/// Use a distinct `client_id` and `auth_file` for each application.
pub struct AuthConfig<'a> {
    pub api_url: &'a str,
    pub api_key: &'a str,
    /// An empty path disables saved credentials.
    pub auth_file: &'a Path,
    pub client_id: &'a str,
    pub display_name: &'a str,
}

impl<'a> AuthConfig<'a> {
    /// CLI login and the runtime it embeds must refresh under the same OAuth client.
    pub fn cli(api_url: &'a str, api_key: &'a str, auth_file: &'a Path) -> Self {
        Self {
            api_url,
            api_key,
            auth_file,
            client_id: "kittengrid-cli",
            display_name: "Kittengrid CLI",
        }
    }

    /// Validate the API origin without including the input in error messages.
    pub fn backend(&self) -> Result<Url, AuthError> {
        backend_url(self.api_url)
    }
}

pub fn backend_url(api_url: &str) -> Result<Url, AuthError> {
    let url = Url::parse(api_url).map_err(|_| AuthError::InvalidApiUrl)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AuthError::InvalidApiUrl);
    }
    Ok(url)
}

impl AuthConfig<'_> {
    fn oauth_backend(&self) -> Result<Url, AuthError> {
        let url = self.backend()?;
        let local = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
        if url.scheme() != "https" && !local {
            return Err(AuthError::InsecureOAuthApiUrl);
        }
        Ok(url)
    }
}
