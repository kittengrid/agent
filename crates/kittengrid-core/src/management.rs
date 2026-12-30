//! Rails-to-node management authentication. Never use a request-provided key or audience.
use axum::{
    body::{to_bytes, Body},
    extract::{OriginalUri, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::Response,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const WINDOW: u64 = 30;
const MAX_NONCES: usize = 4096;
const MAX_BODY: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub enum Recipient {
    Agent,
    Kitten,
}

#[derive(Debug, thiserror::Error)]
#[error("Invalid management identity or Ed25519 verification key")]
pub struct InvalidRegistration;

/// One replay cache per registration, shared by every router clone and tunnel.
#[derive(Debug, Clone)]
pub struct Verifier {
    key: VerifyingKey,
    audience: String,
    registration_id: Uuid,
    nonces: Arc<Mutex<HashMap<Uuid, u64>>>,
}

impl Verifier {
    pub fn new(
        recipient: Recipient,
        public_id: &str,
        registration_id: Uuid,
        public_key: &str,
    ) -> Result<Self, InvalidRegistration> {
        if registration_id.is_nil()
            || public_id.is_empty()
            || !public_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(InvalidRegistration);
        }
        let bytes = decode(public_key).ok_or(InvalidRegistration)?;
        let key = VerifyingKey::from_bytes(&bytes).map_err(|_| InvalidRegistration)?;
        if key.is_weak() {
            return Err(InvalidRegistration);
        }
        let kind = match recipient {
            Recipient::Agent => "agent",
            Recipient::Kitten => "kitten",
        };
        Ok(Self {
            key,
            audience: format!("kittengrid-management-v1\n{kind}\n{public_id}\n{registration_id}"),
            registration_id,
            nonces: Default::default(),
        })
    }

    pub fn registration_id(&self) -> Uuid {
        self.registration_id
    }

    fn verify(
        &self,
        proof: Proof,
        method: &str,
        target: &str,
        body: &[u8],
        now: u64,
    ) -> Result<(), StatusCode> {
        let Proof {
            timestamp,
            nonce,
            signature,
        } = proof;
        if now.abs_diff(timestamp) > WINDOW {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let digest = STANDARD.encode(Sha256::digest(body));
        let message = format!(
            "{}\n{method}\n{target}\n{digest}\n{timestamp}\n{nonce}",
            self.audience
        );
        self.key
            .verify_strict(message.as_bytes(), &signature)
            .map_err(|_| StatusCode::UNAUTHORIZED)?;

        // Only valid signatures consume space. Never evict a still-valid nonce,
        // even for requests signed by a clock ahead of ours.
        let mut seen = self
            .nonces
            .lock()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        seen.retain(|_, expires| *expires >= now);
        if seen.contains_key(&nonce) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        if seen.len() >= MAX_NONCES {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        seen.insert(nonce, timestamp + WINDOW);
        Ok(())
    }
}

fn decode<const N: usize>(value: &str) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    (STANDARD.decode_slice(value, &mut bytes).ok()? == N).then_some(bytes)
}

struct Proof {
    timestamp: u64,
    nonce: Uuid,
    signature: Signature,
}

impl Proof {
    fn parse(headers: &HeaderMap) -> Option<Self> {
        let single = |name: &'static str| {
            let mut values = headers.get_all(name).iter();
            let value = values.next()?.to_str().ok()?;
            values.next().is_none().then_some(value)
        };
        let timestamp = single("x-kittengrid-timestamp")?;
        let nonce = single("x-kittengrid-nonce")?;
        let proof = Self {
            timestamp: timestamp.parse().ok()?,
            nonce: nonce.parse().ok()?,
            signature: Signature::from_bytes(&decode(single("x-kittengrid-signature")?)?),
        };
        (proof.timestamp.to_string() == timestamp && proof.nonce.to_string() == nonce)
            .then_some(proof)
    }
}

pub trait ManagementState {
    /// No active registration means no management access, including at startup.
    fn verifier(&self) -> Option<&Verifier>;
}

/// Axum middleware for privileged routes only. Verify the exact wire bytes before
/// any JSON extraction, then restore those same bytes for the handler.
pub async fn authenticate<S: ManagementState + Send + Sync>(
    State(state): State<Arc<S>>,
    OriginalUri(uri): OriginalUri,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let verifier = state.verifier().ok_or(StatusCode::UNAUTHORIZED)?;
    let proof = Proof::parse(request.headers()).ok_or(StatusCode::UNAUTHORIZED)?;
    let (parts, body) = request.into_parts();
    let body = tokio::time::timeout(Duration::from_secs(10), to_bytes(body, MAX_BODY))
        .await
        .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let target = uri
        .path_and_query()
        .ok_or(StatusCode::BAD_REQUEST)?
        .as_str();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .as_secs();
    verifier.verify(proof, parts.method.as_str(), target, &body, now)?;
    Ok(next.run(Request::from_parts(parts, Body::from(body))).await)
}

#[cfg(test)]
mod tests;
