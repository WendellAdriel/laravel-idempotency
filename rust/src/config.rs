use std::fmt;
use std::str::FromStr;

use laravel::config::Section;
use laravel::http::StatusCode;
use laravel::time::ExactDuration;
use serde::{Deserialize, Serialize};

/// The package's settings, read from the `IDEMPOTENCY_*` environment variables. [`Idempotent`]
/// uses them for every setting a route leaves unset.
///
/// An application changes them in `src/app.rs`, after the environment is read:
///
/// ```no_run
/// use laravel::Application;
/// use laravel_idempotency::{Category, IdempotencyConfig};
///
/// Application::configure().with_config(|config, _| {
///     config.section_mut::<IdempotencyConfig>().dont_cache = vec![Category::ServerError];
/// });
/// ```
///
/// [`Idempotent`]: crate::Idempotent
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct IdempotencyConfig {
    /// How long a stored response is replayed.
    #[env("IDEMPOTENCY_TTL", seconds, default = 3600)]
    pub ttl: ExactDuration,

    /// Whether requests without a key get a `400`. When it's off, they run as usual.
    #[env("IDEMPOTENCY_REQUIRED", default = true)]
    pub required: bool,

    /// Whose requests share keys.
    #[env("IDEMPOTENCY_SCOPE", default = Scope::User)]
    pub scope: Scope,

    /// The request header that carries the key.
    #[env("IDEMPOTENCY_HEADER", default = "Idempotency-Key")]
    pub header: String,

    /// The form, JSON, or query field read when the header is missing, such as the field that
    /// [`field`](crate::field) renders.
    #[env("IDEMPOTENCY_INPUT", default = "_idempotency_key")]
    pub input: String,

    /// How long a request holds its key while it runs. A retry with the same key in that time
    /// gets a `409`.
    #[env("IDEMPOTENCY_LOCK_TIMEOUT", seconds, default = 10)]
    pub lock_timeout: ExactDuration,

    /// The response categories that aren't stored, so a client may retry after them instead of
    /// getting the same response back. Empty by default, so every response is stored.
    pub dont_cache: Vec<Category>,
}

impl IdempotencyConfig {
    /// Returns every problem with the settings, so the application can refuse to start.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();

        if self.ttl.as_secs() < 1 {
            problems.push("the TTL must be at least one second: set `IDEMPOTENCY_TTL`".to_owned());
        }
        if self.lock_timeout.as_secs() < 1 {
            problems.push("the lock timeout must be at least one second: set `IDEMPOTENCY_LOCK_TIMEOUT`".to_owned());
        }
        if laravel::http::header::HeaderName::from_bytes(self.header.as_bytes()).is_err() {
            problems.push(format!(
                "`{}` isn't a valid header name: set `IDEMPOTENCY_HEADER`",
                self.header
            ));
        }

        problems
    }
}

/// Whose requests share idempotency keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Keys belong to the logged-in user, or to the client's IP address for guests.
    User,
    /// Keys belong to the client's IP address.
    Ip,
    /// Every client shares keys.
    Global,
}

impl Scope {
    /// Returns the scope's name: `user`, `ip`, or `global`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Ip => "ip",
            Self::Global => "global",
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Scope {
    type Err = InvalidScope;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "user" => Ok(Self::User),
            "ip" => Ok(Self::Ip),
            "global" => Ok(Self::Global),
            _ => Err(InvalidScope(value.to_owned())),
        }
    }
}

/// The error for a scope name other than `user`, `ip`, or `global`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidScope(String);

impl fmt::Display for InvalidScope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` isn't a scope: use `user`, `ip`, or `global`", self.0)
    }
}

impl std::error::Error for InvalidScope {}

/// A class of response status codes, so [`IdempotencyConfig::dont_cache`] can skip storing a
/// whole class of responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// A `1xx` response.
    Informational,
    /// A `2xx` response.
    Success,
    /// A `3xx` response.
    Redirection,
    /// A `4xx` response.
    ClientError,
    /// A `5xx` response.
    ServerError,
}

impl Category {
    /// Returns the category of a status code.
    ///
    /// ```
    /// use laravel::http::StatusCode;
    /// use laravel_idempotency::Category;
    ///
    /// assert_eq!(Category::of(StatusCode::SERVICE_UNAVAILABLE), Category::ServerError);
    /// ```
    #[must_use]
    pub fn of(status: StatusCode) -> Self {
        match status.as_u16() {
            500.. => Self::ServerError,
            400.. => Self::ClientError,
            300.. => Self::Redirection,
            200.. => Self::Success,
            _ => Self::Informational,
        }
    }
}
