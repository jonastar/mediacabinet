use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use cabinet_core::catalog::CatalogError;
use cabinet_core::file_error::FileError;
use cabinet_core::library::LibraryError;
use serde::Serialize;
use utoipa::ToSchema;

/// Error body for every non-2xx response.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: String,
}

#[derive(Debug)]
pub enum ApiError {
    NotFound,
    BadRequest(String),
    Unauthorized(String),
    /// Signed in, but not allowed: admin only.
    Forbidden,
    /// Signed in, but not allowed, for this reason.
    ForbiddenBecause(String),
    Conflict(String),
    TooManyRequests(String),
    /// A dependency such as the metadata provider is unavailable.
    Unavailable(String),
    /// A file or folder couldn't be read or written. Says which, so that it can
    /// be fixed. A plain 500: tools take 409 as "exists already", and 502 to 504
    /// as no answer.
    File(FileError),
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not found".to_string()),
            ApiError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            ApiError::Unauthorized(message) => (StatusCode::UNAUTHORIZED, message),
            ApiError::Forbidden => (
                StatusCode::FORBIDDEN,
                "Only an admin can do that.".to_string(),
            ),
            ApiError::ForbiddenBecause(message) => (StatusCode::FORBIDDEN, message),
            ApiError::Conflict(message) => (StatusCode::CONFLICT, message),
            ApiError::TooManyRequests(message) => (StatusCode::TOO_MANY_REQUESTS, message),
            ApiError::Unavailable(message) => (StatusCode::SERVICE_UNAVAILABLE, message),
            ApiError::File(e) => {
                tracing::error!(error = %e, cause = %e.cause(), "file operation failed");
                (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
            }
            ApiError::Internal(message) => {
                tracing::error!(error = message, "request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal error".to_string(),
                )
            }
        };
        (status, Json(ErrorBody { error })).into_response()
    }
}

impl From<CatalogError> for ApiError {
    fn from(err: CatalogError) -> Self {
        match err {
            CatalogError::NotFound => ApiError::NotFound,
            CatalogError::InvalidView(_) | CatalogError::Invalid(_) => {
                ApiError::BadRequest(err.to_string())
            }
            CatalogError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

impl From<LibraryError> for ApiError {
    fn from(err: LibraryError) -> Self {
        match err {
            LibraryError::NotFound => ApiError::NotFound,
            LibraryError::Invalid(m) => ApiError::BadRequest(m),
            LibraryError::Conflict(m) => ApiError::Conflict(m),
            LibraryError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        ApiError::Internal(err.to_string())
    }
}

impl From<cabinet_core::accounts::AccountError> for ApiError {
    fn from(err: cabinet_core::accounts::AccountError) -> Self {
        use cabinet_core::accounts::AccountError;
        match err {
            AccountError::NotFound => ApiError::NotFound,
            AccountError::Invalid(m) => ApiError::BadRequest(m),
            AccountError::BadLogin => ApiError::Unauthorized(err.to_string()),
            AccountError::Disabled => ApiError::Unauthorized(err.to_string()),
            AccountError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

impl From<cabinet_core::pairing::PairError> for ApiError {
    fn from(err: cabinet_core::pairing::PairError) -> Self {
        use cabinet_core::pairing::PairError;
        match err {
            PairError::BadName | PairError::UnknownCode => ApiError::BadRequest(err.to_string()),
            PairError::TooManyStarts | PairError::TooManyMisses => {
                ApiError::TooManyRequests(err.to_string())
            }
        }
    }
}

impl From<cabinet_core::guesses::TooManyGuesses> for ApiError {
    fn from(err: cabinet_core::guesses::TooManyGuesses) -> Self {
        ApiError::TooManyRequests(err.to_string())
    }
}

impl From<cabinet_core::sign_in::SignInError> for ApiError {
    fn from(err: cabinet_core::sign_in::SignInError) -> Self {
        use cabinet_core::sign_in::SignInError;
        match err {
            SignInError::NotFound => ApiError::NotFound,
            SignInError::Invalid(m) => ApiError::BadRequest(m),
            SignInError::Refused(m) => ApiError::ForbiddenBecause(m),
            SignInError::Oidc(e) => ApiError::BadRequest(e.to_string()),
            SignInError::Account(e) => e.into(),
            SignInError::Db(e) => ApiError::Internal(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cabinet_core::organize::OrganizeError;

    async fn answer(err: OrganizeError) -> (StatusCode, serde_json::Value) {
        let response = ApiError::from(err).into_response();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 10_000)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn file_errors_are_told_and_database_errors_are_not() {
        let message = "The server isn't allowed to write to /media/movies.";
        let denied = std::io::ErrorKind::PermissionDenied.into();
        let (status, body) = answer(FileError::new(message, denied).into()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["error"], message);

        let (status, body) = answer(sqlx::Error::PoolTimedOut.into()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["error"], "internal error");
    }
}
