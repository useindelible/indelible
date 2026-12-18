use http::StatusCode;
use ind_test_support::{TestAppOptions, spawn_app, spawn_app_with_options};
use serde_json::Value;

const SPEC_PATH: &str = "/api-docs/openapi.json";
const UI_PATH: &str = "/swagger-ui/";

#[tokio::test]
async fn the_instance_serves_the_public_api_reference() {
    let app = spawn_app().await;

    let spec_response = app.get(SPEC_PATH).await;
    assert_eq!(spec_response.status(), StatusCode::OK);
    let served: Value = spec_response.json().await.unwrap();
    assert_eq!(served, ind_http_api::public_api_document().unwrap());
    assert!(served["paths"].get("/api/v1/auth/login").is_none());

    let ui_response = app.get(UI_PATH).await;
    assert_eq!(ui_response.status(), StatusCode::OK);
    let csp = ui_response
        .headers()
        .get(http::header::CONTENT_SECURITY_POLICY)
        .expect("the reference page carries a CSP")
        .to_str()
        .unwrap()
        .to_owned();
    assert!(csp.contains("script-src 'self'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    let page = ui_response.text().await.unwrap();
    assert!(
        !page.contains("https://") && !page.contains("http://"),
        "the reference page must not load anything from another origin"
    );
}

#[tokio::test]
async fn the_api_reference_can_be_switched_off() {
    let app = spawn_app_with_options(TestAppOptions {
        api_docs_enabled: false,
        ..TestAppOptions::default()
    })
    .await;

    assert_eq!(app.get(SPEC_PATH).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(app.get(UI_PATH).await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn api_routes_keep_the_strict_content_security_policy() {
    let app = spawn_app().await;

    let response = app.get("/api/health").await;
    let csp = response
        .headers()
        .get(http::header::CONTENT_SECURITY_POLICY)
        .expect("API responses carry a CSP")
        .to_str()
        .unwrap();
    assert!(csp.starts_with("default-src 'none'"), "{csp}");
    assert!(!csp.contains("script-src"), "{csp}");
}
