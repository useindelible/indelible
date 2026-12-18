use ind_application::AppError;
use ind_domain::DomainError;
use ind_mcp_types::{ItemResult, ItemStatus};
use rmcp::ErrorData;
use rmcp::handler::server::tool::IntoCallToolResult;
use rmcp::model::{CallToolResponse, CallToolResult, ContentBlock};

/// A failure the calling model can read and act on. Reported as a tool result
/// rather than a protocol error, which most clients hide from the model.
#[derive(Debug)]
pub(crate) struct ToolError(String);

impl ToolError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<AppError> for ToolError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Domain(
                error @ (DomainError::Validation { .. }
                | DomainError::NotFound { .. }
                | DomainError::Conflict { .. }),
            ) => Self(error.to_string()),
            AppError::RateLimited => Self::new("rate limited; try again shortly"),
            AppError::QuotaExceeded { .. } | AppError::Forbidden | AppError::Auth => {
                Self(error.to_string())
            }
            AppError::ProviderUnavailable { .. } => Self::new("the AI provider is unavailable"),
            error => {
                tracing::error!(%error, "MCP tool failed");
                Self::new("internal error")
            }
        }
    }
}

/// The outcome of one item of a bulk call.
pub(crate) fn item_result(id: String, outcome: Result<(), AppError>) -> ItemResult {
    let (status, message) = match outcome {
        Ok(()) => (ItemStatus::Ok, None),
        Err(AppError::Domain(error @ DomainError::NotFound { .. })) => {
            (ItemStatus::NotFound, Some(error.to_string()))
        }
        Err(AppError::Domain(
            error @ (DomainError::Validation { .. } | DomainError::Conflict { .. }),
        )) => (ItemStatus::Invalid, Some(error.to_string())),
        Err(error) => (ItemStatus::Failed, Some(ToolError::from(error).0)),
    };
    ItemResult {
        id,
        status,
        message,
    }
}

impl From<DomainError> for ToolError {
    fn from(error: DomainError) -> Self {
        Self::from(AppError::Domain(error))
    }
}

impl IntoCallToolResult for ToolError {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        Ok(CallToolResult::error(vec![ContentBlock::text(self.0)]).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_errors_meant_for_the_caller_keep_their_text() {
        let not_found = ToolError::from(DomainError::NotFound {
            entity: "document",
            id: "doc_1".into(),
        });
        assert_eq!(not_found.0, "document not found: doc_1");

        let internal = ToolError::from(AppError::Repository("connection refused".into()));
        assert_eq!(internal.0, "internal error");

        let broken = ToolError::from(DomainError::InvariantViolation {
            message: "row count mismatch".into(),
        });
        assert_eq!(broken.0, "internal error");
    }
}
