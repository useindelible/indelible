mod dto;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};

pub use dto::ServerCapabilitiesResponse;

use crate::state::AppState;

const CAPABILITIES: &[&str] = &["epub_chapter_list", "note_precondition"];

/// List the optional capabilities this server supports.
#[utoipa::path(
    get,
    path = "/api/v1/server/capabilities",
    responses(
        (status = 200, description = "Capabilities this server supports", body = ServerCapabilitiesResponse),
    ),
    tag = "Server",
)]
pub async fn get_capabilities(State(state): State<AppState>) -> Json<ServerCapabilitiesResponse> {
    Json(ServerCapabilitiesResponse {
        capabilities: CAPABILITIES
            .iter()
            .chain(&state.optional_capabilities)
            .map(ToString::to_string)
            .collect(),
    })
}

pub fn server_routes() -> Router<AppState> {
    Router::new().route("/api/v1/server/capabilities", get(get_capabilities))
}
