//! Map gateway failures to the established HTTP response envelope.

use super::{
    errors::ApiError,
    models::{ErrorDetail, ErrorEnvelope},
};
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

impl ApiError {
    #[must_use]
    pub const fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::EncodeFailed(_) | Self::DecodeFailed(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::BroadcasterUnavailable(_) => StatusCode::BAD_GATEWAY,
            Self::QueueFull(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let code = self.code();
        let message = match self {
            Self::BadRequest(m)
            | Self::EncodeFailed(m)
            | Self::DecodeFailed(m)
            | Self::BroadcasterUnavailable(m)
            | Self::QueueFull(m)
            | Self::Internal(m) => m,
        };

        tracing::error!(
            code,
            http_status = status.as_u16(),
            %message,
            "api error"
        );

        let body = ErrorEnvelope {
            error: ErrorDetail {
                code: code.into(),
                message,
                status: status.as_u16(),
            },
        };

        (status, Json(body)).into_response()
    }
}
