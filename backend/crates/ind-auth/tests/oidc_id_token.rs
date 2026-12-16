#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64::Engine;
use chrono::{Duration, Utc};
use ind_auth::oauth::oidc::OidcOAuth;
use ind_auth::oauth::{OidcFlow, OidcOAuthConfig};
use openidconnect::core::{
    CoreEdDsaPrivateSigningKey, CoreIdToken, CoreIdTokenClaims, CoreJsonWebKeySet,
    CoreJwsSigningAlgorithm,
};
use openidconnect::{
    AccessToken, Audience, EmptyAdditionalClaims, EndUserEmail, EndUserName, IssuerUrl, Nonce,
    PrivateSigningKey, StandardClaims, SubjectIdentifier,
};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CLIENT_ID: &str = "indelible";
const NONCE: &str = "nonce-from-the-authorization-request";
const ACCESS_TOKEN: &str = "provider-access-token";

/// A fresh Ed25519 key, wrapped as the PKCS#8 PEM openidconnect accepts.
fn ed25519_key(kid: &str) -> CoreEdDsaPrivateSigningKey {
    const PKCS8_ED25519_PREFIX: [u8; 16] = [
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    let mut der = PKCS8_ED25519_PREFIX.to_vec();
    der.extend_from_slice(&rand::random::<[u8; 32]>());
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        base64::engine::general_purpose::STANDARD.encode(der)
    );
    CoreEdDsaPrivateSigningKey::from_ed25519_pem(
        &pem,
        Some(openidconnect::JsonWebKeyId::new(kid.into())),
    )
    .unwrap()
}

fn id_token(issuer: &str, key: &CoreEdDsaPrivateSigningKey) -> String {
    let standard = StandardClaims::new(SubjectIdentifier::new("user-123".into()))
        .set_email(Some(EndUserEmail::new("ada@example.com".into())))
        .set_email_verified(Some(true))
        .set_name(Some(EndUserName::new("Ada Lovelace".into()).into()));
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(issuer.into()).unwrap(),
        vec![Audience::new(CLIENT_ID.into())],
        Utc::now() + Duration::minutes(5),
        Utc::now(),
        standard,
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(NONCE.into())));
    let token = CoreIdToken::new(
        claims,
        key,
        CoreJwsSigningAlgorithm::EdDsa,
        Some(&AccessToken::new(ACCESS_TOKEN.into())),
        None,
    )
    .unwrap();
    serde_json::to_value(&token)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

/// Mounts discovery and JWKS for `published`, and a token endpoint that
/// answers each authorization code with the ID token mapped to it.
async fn mount_provider(
    server: &MockServer,
    published: &CoreEdDsaPrivateSigningKey,
    tokens: &[(&str, String)],
) {
    let issuer = server.uri();
    Mock::given(method("GET"))
        .and(path("/.well-known/openid-configuration"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{issuer}/authorize"),
            "token_endpoint": format!("{issuer}/token"),
            "jwks_uri": format!("{issuer}/jwks"),
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["EdDSA"],
        })))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/jwks"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(CoreJsonWebKeySet::new(vec![
                published.as_verification_key(),
            ])),
        )
        .mount(server)
        .await;
    for (code, token) in tokens {
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains(format!("code={code}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": ACCESS_TOKEN,
                "token_type": "Bearer",
                "expires_in": 3600,
                "id_token": token,
            })))
            .mount(server)
            .await;
    }
}

fn flow(nonce: &str) -> OidcFlow {
    OidcFlow {
        csrf_state: "state".into(),
        nonce: nonce.into(),
        pkce_verifier: "a".repeat(43),
    }
}

#[tokio::test]
async fn id_tokens_are_accepted_only_when_signed_by_the_published_key_for_this_nonce() {
    let published = ed25519_key("signing-key");
    // Same key id as the published key, so verification reaches the signature
    // check instead of failing to find a key.
    let stranger = ed25519_key("signing-key");
    let server = MockServer::start().await;
    let issuer = server.uri();
    mount_provider(
        &server,
        &published,
        &[
            ("valid", id_token(&issuer, &published)),
            ("forged", id_token(&issuer, &stranger)),
        ],
    )
    .await;
    let oidc = OidcOAuth::new(&OidcOAuthConfig {
        issuer_url: issuer,
        client_id: CLIENT_ID.into(),
        client_secret: "secret".into(),
        redirect_uri: "http://localhost/callback".into(),
        provider_name: "Test".into(),
        scopes: vec!["openid".into(), "email".into()],
        auto_create_users: false,
    })
    .unwrap();

    let user = oidc.exchange_code("valid", &flow(NONCE)).await.unwrap();
    assert_eq!(user.provider_user_id, "user-123");
    assert_eq!(user.email.as_deref(), Some("ada@example.com"));
    assert_eq!(user.email_verified, Some(true));
    assert_eq!(user.display_name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(user.access_token, ACCESS_TOKEN);

    let forged = oidc
        .exchange_code("forged", &flow(NONCE))
        .await
        .unwrap_err()
        .to_string();
    assert!(forged.contains("Signature verification failed"), "{forged}");

    let replayed = oidc
        .exchange_code("valid", &flow("another-nonce"))
        .await
        .unwrap_err()
        .to_string();
    assert!(replayed.contains("Invalid nonce"), "{replayed}");
}
