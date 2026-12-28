use axum::Router;
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use http::StatusCode;
use ind_http_api::AppState;
use ind_http_api::middleware::RequirePersonalAccessToken;
use ind_mcp::{McpCaller, McpPorts};

use crate::config::ServerConfig;

pub const MCP_PATH: &str = "/mcp";

/// The MCP endpoint, or a plain 404 in its place. The path is always claimed
/// so a disabled endpoint never falls through to the web app's index page.
pub(crate) fn routes(state: &AppState, config: &ServerConfig) -> Router {
    let Some(ports) = served_ports(state, config) else {
        return Router::new().route(MCP_PATH, any(|| async { StatusCode::NOT_FOUND }));
    };

    let service = ind_mcp::http_service(ports, browser_origins(config));
    // `route_layer`, not `layer`: a layer would also wrap this router's
    // fallback and answer every unknown path with 401 once merged.
    Router::new().route_service(MCP_PATH, service).route_layer(
        axum::middleware::from_fn_with_state(state.clone(), authenticate),
    )
}

/// Whether this instance answers at `/mcp`: switched on, and every service the tools
/// call is configured.
pub(crate) fn is_served(state: &AppState, config: &ServerConfig) -> bool {
    served_ports(state, config).is_some()
}

fn served_ports(state: &AppState, config: &ServerConfig) -> Option<McpPorts> {
    config.server.mcp_enabled.then(|| ports(state)).flatten()
}

fn ports(state: &AppState) -> Option<McpPorts> {
    let ports = McpPorts {
        library: state.library_ops.clone()?,
        filters: state.smart_list_ops.clone()?,
        tags: state.tag_ops.clone()?,
        search: state.search_ops.clone()?,
        mila: state.mila_chat_ops.clone(),
        reader: state.document_reader_ops.clone()?,
        content: state.document_content_ops.clone()?,
        provided_saves: state.extension_save_ops.clone()?,
        highlights: state.highlight_ops.clone()?,
        exports: state.library_export_ops.clone()?,
    };
    Some(ports)
}

/// MCP accepts API keys only. Session and extension credentials are refused
/// here, before the request reaches the protocol layer.
async fn authenticate(
    RequirePersonalAccessToken {
        principal,
        token_id,
        permissions,
    }: RequirePersonalAccessToken,
    mut request: Request,
    next: Next,
) -> Response {
    request.extensions_mut().insert(McpCaller {
        user_id: principal.user_id,
        token_id,
        permissions,
    });
    next.run(request).await.into_response()
}

/// The origins a browser may call the endpoint from, each with an explicit
/// port: the MCP transport treats an origin without one as matching any port.
fn browser_origins(config: &ServerConfig) -> Vec<String> {
    let mut origins: Vec<String> = [&config.server.base_url, &config.cors.frontend_url]
        .into_iter()
        .chain(&config.cors.origins)
        .filter_map(|origin| explicit_origin(origin))
        .collect();
    origins.sort();
    origins.dedup();
    origins
}

fn explicit_origin(origin: &str) -> Option<String> {
    let url = url::Url::parse(origin).ok()?;
    let host = url.host_str()?;
    let port = url.port_or_known_default()?;
    Some(format!("{}://{host}:{port}", url.scheme()))
}

#[cfg(test)]
mod tests {
    use super::explicit_origin;

    #[test]
    fn origins_gain_their_scheme_default_port() {
        assert_eq!(
            explicit_origin("https://read.example.com").as_deref(),
            Some("https://read.example.com:443")
        );
        assert_eq!(
            explicit_origin("http://localhost:5173/").as_deref(),
            Some("http://localhost:5173")
        );
        assert_eq!(explicit_origin("not a url"), None);
    }
}
