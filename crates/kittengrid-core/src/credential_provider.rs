//! Resolve runtime credentials and persist rotating OAuth sessions.
use crate::{authn, oauth::OAuthManager, AuthConfig, AuthError};

impl AuthConfig<'_> {
    /// Resolve the bearer on each request. An explicit key takes precedence over
    /// saved credentials. Returns an empty string when no credentials are set.
    pub async fn bearer(&self) -> Result<String, AuthError> {
        if !self.api_key.is_empty() {
            return Ok(self.api_key.to_owned());
        }
        if self.auth_file.as_os_str().is_empty() || authn::load(self.auth_file, false)?.is_none() {
            return Ok(String::new());
        }
        // Refresh tokens rotate: reread under the storage lock and keep it until
        // replacement credentials have been persisted.
        let _lock = authn::lock(self.auth_file).await?;
        let mut auth = authn::load(self.auth_file, true)?
            .ok_or_else(|| authn::failure("Saved credentials missing; run login again"))?;
        if let Some(key) = auth.api_key {
            return Ok(key);
        }
        let oauth = auth
            .oauth
            .as_mut()
            .ok_or_else(|| authn::failure("No OAuth credentials; run login again"))?;
        let manager = OAuthManager::for_session(self, oauth)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if oauth.expires_at <= now.saturating_add(60) {
            *oauth = manager.refresh(oauth).await?;
            // Never send an access token if its rotating refresh token wasn't saved.
            authn::save(self.auth_file, &auth)?;
        }
        Ok(auth.oauth.unwrap().access_token)
    }

    /// Revoke this client's stored OAuth pair without refreshing it. A failed
    /// revocation retains the file for retry. API keys are never revoked.
    pub async fn logout(&self) -> Result<bool, AuthError> {
        if self.auth_file.as_os_str().is_empty() {
            return Err(authn::failure("Logout requires an authentication file"));
        }
        // Serialize with login and rotating refresh. A concurrent refresh may
        // have replaced the token pair before we acquired this lock.
        let _lock = authn::lock(self.auth_file).await?;
        let Some(mut auth) = authn::load(self.auth_file, false)? else {
            return Ok(false);
        };
        let Some(oauth) = auth.oauth.take() else {
            return Ok(false);
        };
        OAuthManager::for_session(self, &oauth)?
            .revoke(&oauth)
            .await?;
        authn::remove_session(self.auth_file, &auth)?;
        Ok(true)
    }
}
