use super::*;

// Same deterministic OpenSSL vector as Rails' Management::RequestSigner spec.
const KEY: &str = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=";
const ID: &str = "7ia79uwdfc4j";
const REG: &str = "5c7bbfe8-a6b1-4f48-aeb8-72d25dcc2399";
const NONCE: &str = "550e8400-e29b-41d4-a716-446655440000";
const SIGNATURE: &str =
    "hCfpnqCuI589QX17fYc07kEC9oF7mi7x+oeI4wKkXPfrmZJEJvHq6i0hwYJFt71gnH5Ce2mUHK05d3bzl/rrAQ==";
const TIMESTAMP: u64 = 1798560000;
const PATH: &str = "/sys/shutdown";
const BODY: &[u8] =
    br#"{"message":"stop","registration_id":"5c7bbfe8-a6b1-4f48-aeb8-72d25dcc2399"}"#;

fn verifier() -> Verifier {
    Verifier::new(Recipient::Agent, ID, REG.parse().unwrap(), KEY).unwrap()
}

fn headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("x-kittengrid-timestamp", TIMESTAMP.into());
    headers.insert("x-kittengrid-nonce", NONCE.parse().unwrap());
    headers.insert("x-kittengrid-signature", SIGNATURE.parse().unwrap());
    headers
}

fn proof() -> Proof {
    Proof::parse(&headers()).unwrap()
}

#[test]
fn rails_signature_is_bound_to_registration_recipient_and_request() {
    let reg = REG.parse().unwrap();
    for wrong in [
        Verifier::new(Recipient::Kitten, ID, reg, KEY),
        Verifier::new(Recipient::Agent, "other", reg, KEY),
        Verifier::new(Recipient::Agent, ID, Uuid::from_u128(2), KEY),
    ] {
        assert_eq!(
            wrong
                .unwrap()
                .verify(proof(), "POST", PATH, BODY, TIMESTAMP),
            Err(StatusCode::UNAUTHORIZED)
        );
    }
    let v = verifier();
    for (method, path, body) in [
        ("PUT", PATH, BODY),
        ("POST", "/sys/shutdown?force=1", BODY),
        ("POST", PATH, &b"{}"[..]),
    ] {
        assert_eq!(
            v.verify(proof(), method, path, body, TIMESTAMP),
            Err(StatusCode::UNAUTHORIZED)
        );
    }
    for invalid in [
        Proof {
            nonce: Uuid::nil(),
            ..proof()
        },
        Proof {
            timestamp: TIMESTAMP + 1,
            ..proof()
        },
        Proof {
            signature: Signature::from_bytes(&[0; 64]),
            ..proof()
        },
    ] {
        assert_eq!(
            v.verify(invalid, "POST", PATH, BODY, TIMESTAMP),
            Err(StatusCode::UNAUTHORIZED)
        );
    }
    // Invalid requests cannot poison the replay cache.
    v.verify(proof(), "POST", PATH, BODY, TIMESTAMP).unwrap();
}

#[test]
fn reject_malformed_keys_and_ambiguous_headers() {
    for key in ["", "not base64", "AAAA", &STANDARD.encode([0; 32])] {
        assert!(Verifier::new(Recipient::Agent, ID, REG.parse().unwrap(), key).is_err());
    }
    assert!(Verifier::new(Recipient::Agent, ID, Uuid::nil(), KEY).is_err());
    for (name, value) in headers().iter() {
        let mut h = headers();
        h.remove(name);
        assert!(Proof::parse(&h).is_none());
        h.insert(name.clone(), "invalid".parse().unwrap());
        assert!(Proof::parse(&h).is_none());
        h.insert(name.clone(), value.clone());
        h.append(name.clone(), value.clone());
        assert!(Proof::parse(&h).is_none());
    }
}

#[test]
fn timestamp_bounds_cover_future_skew_and_replays_across_clones() {
    let v = verifier();
    for now in [TIMESTAMP - WINDOW - 1, TIMESTAMP + WINDOW + 1] {
        assert_eq!(
            v.verify(proof(), "POST", PATH, BODY, now),
            Err(StatusCode::UNAUTHORIZED)
        );
    }
    v.verify(proof(), "POST", PATH, BODY, TIMESTAMP - WINDOW)
        .unwrap();
    assert_eq!(
        v.clone()
            .verify(proof(), "POST", PATH, BODY, TIMESTAMP + WINDOW),
        Err(StatusCode::UNAUTHORIZED)
    );
}

#[test]
fn full_cache_fails_closed_until_entries_expire() {
    let v = verifier();
    v.nonces
        .lock()
        .unwrap()
        .extend((0..MAX_NONCES).map(|id| (Uuid::from_u128(id as u128), TIMESTAMP)));
    assert_eq!(
        v.verify(proof(), "POST", PATH, BODY, TIMESTAMP),
        Err(StatusCode::SERVICE_UNAVAILABLE)
    );
    v.verify(proof(), "POST", PATH, BODY, TIMESTAMP + 1)
        .unwrap();
    assert_eq!(v.nonces.lock().unwrap().len(), 1);
}
