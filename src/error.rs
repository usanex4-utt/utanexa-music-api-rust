use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// Same `{"detail": "..."}` shape as the other UtaNexa services.
pub struct ApiError(pub StatusCode, pub &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "detail": self.1 }))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        eprintln!("Database error: {error}");
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Music database unavailable",
        )
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
