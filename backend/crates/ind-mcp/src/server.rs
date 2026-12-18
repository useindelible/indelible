use std::sync::Arc;

use ind_application::ports::{
    DocumentContentOperations, DocumentReaderOperations, ExtensionSaveOperations,
    HighlightOperations, LibraryExportOperations, LibraryOperations, MilaChatPort,
    SearchOperations, SmartListOperations, TagOperations,
};
use ind_domain::{DocumentRef, LibraryEntryWithDocument, UserId};
use rmcp::handler::server::common::reject_cursor;
use rmcp::handler::server::tool::{ToolCallContext, ToolRouter};
use rmcp::model::{
    CacheScope, CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult,
    PaginatedRequestParams, ProtocolVersion, ResultType, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};

use crate::access::{caller, required_permission};
use crate::errors::ToolError;

const INSTRUCTIONS: &str = "Indelible is the user's read-it-later library: saved articles, PDFs, \
EPUBs, emails and videos, with their highlights, notes and tags. Documents are named by a \
document id (doc_...) or a library id (lib_...); every tool accepts either.";

/// The application services the tools call. The same ports the HTTP routes use.
#[derive(Clone)]
pub struct McpPorts {
    pub library: Arc<dyn LibraryOperations>,
    /// Evaluates filter expressions over the library; `list_documents` builds one.
    pub filters: Arc<dyn SmartListOperations>,
    pub tags: Arc<dyn TagOperations>,
    pub search: Arc<dyn SearchOperations>,
    /// Absent on an instance with no AI provider configured.
    pub mila: Option<Arc<dyn MilaChatPort>>,
    pub reader: Arc<dyn DocumentReaderOperations>,
    pub content: Arc<dyn DocumentContentOperations>,
    /// Saves that arrive with their content, as the browser extension's do.
    pub provided_saves: Arc<dyn ExtensionSaveOperations>,
    pub highlights: Arc<dyn HighlightOperations>,
    pub exports: Arc<dyn LibraryExportOperations>,
}

#[derive(Clone)]
pub struct McpServer {
    pub(crate) ports: McpPorts,
    router: Arc<ToolRouter<Self>>,
}

impl McpServer {
    pub fn new(ports: McpPorts) -> Self {
        let router = Self::document_tools()
            + Self::content_tools()
            + Self::edit_tools()
            + Self::save_tools()
            + Self::tag_tools()
            + Self::highlight_tools()
            + Self::highlight_list_tools()
            + Self::highlight_write_tools()
            + Self::export_tools();
        Self {
            ports,
            router: Arc::new(router),
        }
    }

    pub(crate) async fn saved_document(
        &self,
        user_id: UserId,
        document: &str,
    ) -> Result<LibraryEntryWithDocument, ToolError> {
        let reference: DocumentRef = document.parse()?;
        self.ports
            .library
            .resolve(user_id, reference)
            .await?
            .ok_or_else(|| ToolError::new(format!("no saved document with id {document}")))
    }
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("indelible", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        let caller = caller(&context)?;
        let tools = self
            .router
            .list_all()
            .into_iter()
            .filter(|tool| caller.allows(required_permission(tool)))
            .collect();
        let supports_cache_hints = context
            .protocol_version()
            .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28);

        Ok(ListToolsResult {
            result_type: Some(ResultType::COMPLETE),
            tools,
            meta: None,
            next_cursor: None,
            ttl_ms: supports_cache_hints.then_some(0),
            // The list depends on the key's permissions, so it must not be
            // shared between callers.
            cache_scope: supports_cache_hints.then_some(CacheScope::Private),
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.router
            .call(ToolCallContext::new(self, request, context))
            .await
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.router.get(name).cloned()
    }
}

pub type McpHttpService = StreamableHttpService<McpServer, NeverSessionManager>;

/// The MCP endpoint as an HTTP service. Every request stands alone: no
/// sessions, so any API instance can answer any request.
///
/// `allowed_origins` are the browser origins that may call it. Requests
/// without an `Origin` header, which is every non-browser client, pass.
pub fn http_service(ports: McpPorts, allowed_origins: Vec<String>) -> McpHttpService {
    let server = McpServer::new(ports);
    // Host validation guards unauthenticated local servers against DNS
    // rebinding. Every request here carries an API key the attacking page does
    // not have, and reverse proxies commonly rewrite Host, so it is off.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None)
        .disable_allowed_hosts()
        .with_allowed_origins(allowed_origins);

    StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(NeverSessionManager::default()),
        config,
    )
}
