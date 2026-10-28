use std::fmt;
use std::time::Duration;

/// An API error (`status` > 0, `code` from the response body) or a client-side failure
/// (`status` 0: `truncated`, `network`, `timeout`, `decode`).
/// Codes: <https://docs.bloklake.com/api-reference/errors>
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub status: u16,
    pub code: String,
    pub message: String,
    /// From `Retry-After`, when the server sent it.
    pub retry_after: Option<Duration>,
    /// `X-Request-Id` of the response: quote it to support.
    pub request_id: Option<String>,
}

impl Error {
    pub(crate) fn client(code: &str, message: impl Into<String>) -> Self {
        Self {
            status: 0,
            code: code.into(),
            message: message.into(),
            retry_after: None,
            request_id: None,
        }
    }

    /// Worth retrying as is: rate limits, busy or failing servers, broken connections.
    pub fn retryable(&self) -> bool {
        self.status == 429 || self.status >= 500 || matches!(self.code.as_str(), "truncated" | "network" | "timeout")
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.status > 0 {
            write!(f, "{} ", self.status)?;
        }
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;
