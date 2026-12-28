use axum::extract::FromRequestParts;
use http::request::Parts;
use ind_domain::{ApiPermission, ApiTokenId};

use crate::error::ApiError;
use crate::middleware::auth::{ApiCredential, Principal, extract_principal};
use crate::state::AppState;

/// Admits any valid API token, whatever its permissions. For operations about
/// the token itself, which a narrowly scoped token must still be able to call.
pub struct RequirePersonalAccessToken {
    pub principal: Principal,
    pub token_id: ApiTokenId,
    pub permissions: Vec<ApiPermission>,
}

impl FromRequestParts<AppState> for RequirePersonalAccessToken {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let principal = extract_principal(parts, state).await?;
        let ApiCredential::PersonalAccessToken {
            token_id,
            permissions,
        } = &principal.credential
        else {
            return Err(ApiError::Forbidden {
                message: "API token required".to_string(),
            });
        };
        let token_id = *token_id;
        let permissions = permissions.clone();
        if !principal.user.email_verified {
            return Err(ApiError::Forbidden {
                message: "email verification required".to_string(),
            });
        }

        Ok(Self {
            principal,
            token_id,
            permissions,
        })
    }
}
