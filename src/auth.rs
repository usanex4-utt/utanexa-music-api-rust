use crate::{error::ApiError, AppState};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts, HeaderMap, StatusCode},
};

/// A logged-in UtaNexa user, checked against the shared `user_sessions` table.
pub struct User(pub i32);

/// Caller holding the MUSIC_ADMIN_KEY secret.
pub struct Admin;

fn session_token(headers: &HeaderMap) -> Option<&str> {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());

    if let Some(token) = text(header::AUTHORIZATION).and_then(|v| v.strip_prefix("Bearer ")) {
        return Some(token);
    }

    text(header::COOKIE)?
        .split(';')
        .find_map(|part| part.trim().strip_prefix("usanex_session="))
}

impl FromRequestParts<AppState> for User {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let denied = ApiError(StatusCode::UNAUTHORIZED, "Login required");

        let Some(token) = session_token(&parts.headers).filter(|t| !t.is_empty()) else {
            return Err(denied);
        };

        let user_id: Option<i32> = sqlx::query_scalar(
            "SELECT user_id FROM user_sessions \
             WHERE session_token=$1 AND is_active=TRUE AND expires_at>NOW() LIMIT 1",
        )
        .bind(token)
        .fetch_optional(&state.db)
        .await?;

        user_id.map(User).ok_or(denied)
    }
}

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let given = parts.headers.get("x-admin-key").map(|v| v.as_bytes());

        match (&state.admin_key, given) {
            (Some(expected), Some(given)) if same(expected.as_bytes(), given) => Ok(Admin),
            _ => Err(ApiError(StatusCode::FORBIDDEN, "Admin access required")),
        }
    }
}

// Compares every byte so response time does not reveal how much of the key matched.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}
