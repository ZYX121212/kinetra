use crate::OpenAiError;
use reqwest::header::HeaderValue;
use std::fmt;

/// Fixed model candidate approved for the first autonomous simulation stage.
pub const MODEL_SNAPSHOT: &str = "gpt-5.4-2026-03-05";

/// Sensitive authentication header owned only by the external model adapter.
///
/// Debug output is redacted. This does not claim secure memory erasure.
pub struct ApiKey(pub(crate) HeaderValue);
impl ApiKey {
    /// Validates a bounded secret without logging its value.
    ///
    /// # Errors
    /// Rejects empty, oversized, whitespace or invalid header values.
    pub fn new(value: &str) -> Result<Self, OpenAiError> {
        if value.is_empty() || value.len() > 512 || value.bytes().any(|b| b.is_ascii_whitespace()) {
            return Err(OpenAiError::InvalidApiKey);
        }
        let mut header = HeaderValue::from_str(&format!("Bearer {value}"))
            .map_err(|_| OpenAiError::InvalidApiKey)?;
        header.set_sensitive(true);
        Ok(Self(header))
    }
    /// Reads the local environment without exposing the secret on failure.
    ///
    /// # Errors
    /// Rejects missing, non-Unicode or invalid `OPENAI_API_KEY`.
    pub fn from_env() -> Result<Self, OpenAiError> {
        let value = std::env::var("OPENAI_API_KEY").map_err(|_| OpenAiError::InvalidApiKey)?;
        Self::new(&value)
    }
}
impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey([REDACTED])")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_is_bounded_redacted_and_sensitive() {
        let key = ApiKey::new("fixture-secret-never-live").expect("fake key");
        assert!(!format!("{key:?}").contains("fixture-secret"));
        assert!(key.0.is_sensitive());
        for value in ["", "a b", "a\nb", &"x".repeat(513)] {
            assert!(matches!(
                ApiKey::new(value),
                Err(OpenAiError::InvalidApiKey)
            ));
        }
    }
}
