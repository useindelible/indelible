use ind_domain::{ApiPermission, ApiTokenId, EventOrigin, UserId};
use rmcp::handler::server::common::{AsRequestContext, FromContextPart};
use rmcp::model::Tool;
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer};

/// The API key behind an MCP request. The HTTP layer authenticates the key and
/// puts this in the request's extensions before the request reaches a tool.
#[derive(Debug, Clone)]
pub struct McpCaller {
    pub user_id: UserId,
    pub token_id: ApiTokenId,
    pub permissions: Vec<ApiPermission>,
}

impl McpCaller {
    pub(crate) fn allows(&self, permission: ApiPermission) -> bool {
        self.permissions.contains(&permission)
    }
}

pub(crate) fn caller(context: &RequestContext<RoleServer>) -> Result<&McpCaller, ErrorData> {
    context
        .extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<McpCaller>())
        .ok_or_else(|| ErrorData::internal_error("request is not authenticated", None))
}

fn authorize(
    context: &RequestContext<RoleServer>,
    required: ApiPermission,
) -> Result<UserId, ErrorData> {
    let caller = caller(context)?;
    if !caller.allows(required) {
        return Err(ErrorData::invalid_request(
            format!("this API key lacks the {} permission", required.as_str()),
            None,
        ));
    }
    Ok(caller.user_id)
}

/// What a key needs to run a tool. A tool that takes [`ReadAccess`] declares
/// itself read-only, so the tool list and the tool's own check agree.
pub(crate) fn required_permission(tool: &Tool) -> ApiPermission {
    let read_only = tool
        .annotations
        .as_ref()
        .and_then(|annotations| annotations.read_only_hint)
        .unwrap_or(false);
    if read_only {
        ApiPermission::LibraryRead
    } else {
        ApiPermission::LibraryWrite
    }
}

/// The caller, proven to hold `library:write`.
pub(crate) struct WriteAccess(pub UserId);

impl<C: AsRequestContext> FromContextPart<C> for WriteAccess {
    fn from_context_part(context: &mut C) -> Result<Self, ErrorData> {
        authorize(context.as_request_context(), ApiPermission::LibraryWrite).map(Self)
    }
}

/// The caller, proven to hold `library:read`. A tool has no other way to learn
/// whose library it is working on.
pub(crate) struct ReadAccess(pub UserId);

impl<C: AsRequestContext> FromContextPart<C> for ReadAccess {
    fn from_context_part(context: &mut C) -> Result<Self, ErrorData> {
        authorize(context.as_request_context(), ApiPermission::LibraryRead).map(Self)
    }
}

/// Who a reading-state change is attributed to: the API key making the call.
pub(crate) struct Origin(pub EventOrigin);

impl<C: AsRequestContext> FromContextPart<C> for Origin {
    fn from_context_part(context: &mut C) -> Result<Self, ErrorData> {
        caller(context.as_request_context())
            .map(|caller| Self(EventOrigin::ApiToken(caller.token_id)))
    }
}

/// Whether the key may send the user's words to an AI provider. Tools that can work
/// without one ask for this instead of failing a key that lacks `ai:use`.
pub(crate) struct AiAccess(pub bool);

impl<C: AsRequestContext> FromContextPart<C> for AiAccess {
    fn from_context_part(context: &mut C) -> Result<Self, ErrorData> {
        caller(context.as_request_context()).map(|caller| Self(caller.allows(ApiPermission::AiUse)))
    }
}
