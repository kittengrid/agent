use super::*;
use crate::authn::{save_login, OAuthCredentials};
use crate::oauth::{AuthorizationMode, OAuthManager};

fn config(path: &Path) -> AuthConfig<'_> {
    AuthConfig {
        api_url: "https://backend.example",
        api_key: "",
        auth_file: path,
        client_id: "test-client",
        display_name: "Test client",
    }
}

#[test]
fn oauth_requires_https_except_for_localhost() {
    let mut config = config(Path::new(""));
    for api_url in [
        "https://backend.example",
        "http://localhost:3000",
        "http://127.0.0.1:3000",
        "http://[::1]:3000",
    ] {
        config.api_url = api_url;
        assert!(config.oauth_backend().is_ok());
    }
    config.api_url = "http://backend.example";
    assert!(config.backend().is_ok());
    assert!(matches!(
        config.oauth_backend(),
        Err(AuthError::InsecureOAuthApiUrl)
    ));
}

#[tokio::test]
async fn authorization_uses_the_calling_applications_client_id() {
    let config = config(Path::new(""));
    let pending = OAuthManager::new(&config)
        .unwrap()
        .begin_authorization(AuthorizationMode::Manual)
        .await
        .unwrap();
    assert!(pending
        .url
        .query_pairs()
        .any(|(key, value)| key == "client_id" && value == config.client_id));
}

fn session(client_id: &str, expires_at: u64) -> OAuthCredentials {
    OAuthCredentials {
        client_id: client_id.into(),
        access_token: format!("{client_id}-access"),
        refresh_token: format!("{client_id}-refresh"),
        expires_at,
    }
}

#[tokio::test]
async fn cannot_use_refresh_or_replace_another_applications_session() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("authn.json");
    let config = config(&path);
    for expires_at in [u64::MAX, 0] {
        save_login(&path, session("other-client", expires_at))
            .await
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(matches!(
            config.bearer().await,
            Err(AuthError::ClientMismatch)
        ));
        let options = LoginOptions {
            manual: true,
            no_browser: true,
        };
        assert!(matches!(
            login(&config, &options).await,
            Err(AuthError::ClientMismatch)
        ));
        assert!(matches!(
            save_login(&path, session(config.client_id, u64::MAX)).await,
            Err(AuthError::ClientMismatch)
        ));
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    let own_path = dir.path().join("own.json");
    let own = AuthConfig {
        auth_file: &own_path,
        ..config
    };
    save_login(&own_path, session(own.client_id, u64::MAX))
        .await
        .unwrap();
    assert_eq!(own.bearer().await.unwrap(), "test-client-access");
}
