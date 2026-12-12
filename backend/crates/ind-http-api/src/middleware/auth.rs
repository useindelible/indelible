use http::HeaderMap;
use http::request::Parts;
use ind_application::ports::AuthPortError;
use ind_domain::{ApiPermission, ApiTokenId, ClientType, User, UserId, UserStatus};

use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Clone)]
pub enum ApiCredential {
    UserAccessJwt {
        client_type: ClientType,
    },
    PersonalAccessToken {
        token_id: ApiTokenId,
        permissions: Vec<ApiPermission>,
    },
}

#[derive(Debug, Clone)]
pub struct Principal {
    pub user: User,
    pub user_id: UserId,
    pub credential: ApiCredential,
}

fn require_active(user: User) -> Result<User, ApiError> {
    if user.status != UserStatus::Active {
        return Err(ApiError::Unauthorized {
            message: "account is not active".to_string(),
        });
    }
    Ok(user)
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(http::header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then(|| token.to_owned())
}

fn credential_check_failed(error: AuthPortError) -> ApiError {
    match error {
        AuthPortError::Rejected(message) => ApiError::Unauthorized { message },
        AuthPortError::Unavailable(message) => ApiError::Internal { message },
    }
}

pub(super) async fn extract_principal(
    parts: &mut Parts,
    state: &AppState,
) -> Result<Principal, ApiError> {
    let bearer_token =
        extract_bearer_token(&parts.headers).ok_or_else(|| ApiError::Unauthorized {
            message: "authentication required".to_string(),
        })?;

    let (user_id, credential) =
        if bearer_token.starts_with("ind_") {
            let validated = state
                .token_validator
                .validate_api_token(&bearer_token)
                .await
                .map_err(credential_check_failed)?;
            let token = validated.token;
            (
                token.user_id,
                ApiCredential::PersonalAccessToken {
                    token_id: token.id,
                    permissions: token.permissions,
                },
            )
        } else {
            let claims = ind_auth::validate_access_token(&bearer_token, &state.jwt_secret)
                .map_err(|error| ApiError::Unauthorized {
                    message: error.to_string(),
                })?;
            let user_id = claims.user_id().map_err(|error| ApiError::Unauthorized {
                message: error.to_string(),
            })?;
            let client_type = claims
                .client_type()
                .map_err(|error| ApiError::Unauthorized {
                    message: error.to_string(),
                })?;
            (user_id, ApiCredential::UserAccessJwt { client_type })
        };

    let user = state
        .user_lookup
        .get_user_by_id(user_id)
        .await
        .map_err(credential_check_failed)?
        .ok_or_else(|| ApiError::Unauthorized {
            message: "user not found".to_string(),
        })?;
    let user = require_active(user)?;
    enforce_user_rate_limit(state, user.id).await?;

    Ok(Principal {
        user_id: user.id,
        user,
        credential,
    })
}

async fn enforce_user_rate_limit(state: &AppState, user_id: UserId) -> Result<(), ApiError> {
    match state.user_rate_limiter.check(&user_id.to_string()).await {
        Ok(()) => Ok(()),
        Err(_retry_after) => Err(ApiError::RateLimited),
    }
}

#[cfg(test)]
mod tests {
    use axum::response::IntoResponse;
    use http::{HeaderMap, HeaderValue, StatusCode};
    use ind_application::ports::AuthPortError;

    use super::{credential_check_failed, extract_bearer_token};

    fn bearer(header: &str) -> Option<String> {
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::AUTHORIZATION,
            HeaderValue::from_str(header).unwrap(),
        );
        extract_bearer_token(&headers)
    }

    #[test]
    fn bearer_scheme_is_matched_without_regard_to_case() {
        for header in ["Bearer ind_abc", "bearer ind_abc", "BEARER  ind_abc "] {
            assert_eq!(bearer(header).as_deref(), Some("ind_abc"), "{header}");
        }
        for header in ["Basic ind_abc", "Bearer", "Bearer ", "ind_abc"] {
            assert_eq!(bearer(header), None, "{header}");
        }
        assert_eq!(extract_bearer_token(&HeaderMap::new()), None);
    }

    #[test]
    fn only_a_refused_credential_is_unauthorized() {
        let refused = credential_check_failed(AuthPortError::rejected("token expired"));
        assert_eq!(refused.into_response().status(), StatusCode::UNAUTHORIZED);

        let outage = credential_check_failed(AuthPortError::unavailable("pool timed out"));
        assert_eq!(
            outage.into_response().status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}
