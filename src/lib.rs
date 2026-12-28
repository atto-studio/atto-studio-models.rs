//! Model provider adapters for [Atto Studio](https://github.com/atto-studio).
//!
//! Normalizes local and remote inference APIs. This crate does not train models
//! and does not decide product policy: it enforces explicit remote-transmission
//! consent, redacts credentials, bounds streams and refuses silent fallback
//! across trust boundaries.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

/// Maximum bytes for a text delta.
pub const MAX_CHUNK_BYTES: usize = 65_536;
/// Maximum messages in one request.
pub const MAX_MESSAGES: usize = 256;
/// Maximum structured response bytes.
pub const MAX_STRUCTURED_BYTES: usize = 1_048_576;

/// Local deterministic one-shot scripted provider retained from the earlier
/// prototype contract. It yields at most one response and performs no network
/// access or credential handling.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Scripted(pub Option<String>);

impl Iterator for Scripted {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        self.0.take()
    }
}

/// A credential that never appears in Debug/Display output.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    /// Wrap a secret.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Explicitly borrow the secret.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Trust class of a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustClass {
    /// Runs on the local machine.
    Local,
    /// Sends data to a remote service.
    Remote,
}

/// Advertised provider capabilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderCapabilities {
    /// Supports token streaming.
    pub streaming: bool,
    /// Supports structured/JSON output.
    pub structured: bool,
    /// Supports tool calls.
    pub tools: bool,
    /// Maximum context tokens.
    pub max_context: u64,
    /// Trust class.
    pub trust: TrustClass,
}

/// A conversation message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// `system`, `user` or `assistant`.
    pub role: String,
    /// Bounded content.
    pub content: String,
}

/// Normalized request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRequest {
    /// Model name (bounded, safe characters).
    pub model: String,
    /// Conversation messages.
    pub messages: Vec<Message>,
    /// Maximum output tokens.
    pub max_tokens: u32,
    /// Whether to stream.
    pub stream: bool,
}

impl ModelRequest {
    /// Validate request bounds.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.model.is_empty()
            || self.model.len() > 128
            || !self
                .model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b':'))
        {
            return Err(ModelError::InvalidRequest);
        }
        if self.messages.is_empty() || self.messages.len() > MAX_MESSAGES {
            return Err(ModelError::InvalidRequest);
        }
        for message in &self.messages {
            if !matches!(message.role.as_str(), "system" | "user" | "assistant")
                || message.content.len() > MAX_CHUNK_BYTES
            {
                return Err(ModelError::InvalidRequest);
            }
        }
        if self.max_tokens == 0 || self.max_tokens > 100_000 {
            return Err(ModelError::InvalidRequest);
        }
        Ok(())
    }
}

/// Provider stream events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StreamEvent {
    /// Stream started.
    Started {
        /// Provider id.
        provider: String,
        /// Model name.
        model: String,
    },
    /// Incremental text.
    TextDelta {
        /// Delta text.
        text: String,
    },
    /// Token usage.
    Usage {
        /// Input tokens.
        input: u64,
        /// Output tokens.
        output: u64,
    },
    /// Stream finished.
    Done {
        /// Finish reason.
        finish_reason: String,
    },
}

/// Model/provider failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// Unknown provider id.
    UnknownProvider,
    /// Remote transmission requires explicit consent.
    ConsentRequired,
    /// Fallback across trust boundaries is forbidden.
    CrossTrustFallbackDenied,
    /// Provider emitted a malformed or oversized event.
    MalformedEvent,
    /// Text chunk exceeded [`MAX_CHUNK_BYTES`].
    ChunkTooLarge,
    /// Cancellation was observed.
    Cancelled,
    /// Provider rate limited the request.
    RateLimited {
        /// Suggested retry delay.
        retry_after_ms: u64,
    },
    /// Request failed validation.
    InvalidRequest,
    /// Provider-side failure.
    ProviderError,
    /// Structured output was not valid JSON or did not match the schema.
    InvalidStructuredOutput,
}

impl ModelError {
    /// Stable snake_case code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnknownProvider => "unknown_provider",
            Self::ConsentRequired => "consent_required",
            Self::CrossTrustFallbackDenied => "cross_trust_fallback_denied",
            Self::MalformedEvent => "malformed_event",
            Self::ChunkTooLarge => "chunk_too_large",
            Self::Cancelled => "cancelled",
            Self::RateLimited { .. } => "rate_limited",
            Self::InvalidRequest => "invalid_request",
            Self::ProviderError => "provider_error",
            Self::InvalidStructuredOutput => "invalid_structured_output",
        }
    }
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownProvider => "unknown provider",
            Self::ConsentRequired => "explicit consent is required for remote inference",
            Self::CrossTrustFallbackDenied => "cross-trust provider fallback denied",
            Self::MalformedEvent => "malformed provider event",
            Self::ChunkTooLarge => "provider chunk too large",
            Self::Cancelled => "inference cancelled",
            Self::RateLimited { .. } => "provider rate limited",
            Self::InvalidRequest => "invalid model request",
            Self::ProviderError => "provider error",
            Self::InvalidStructuredOutput => "invalid structured output",
        })
    }
}

impl std::error::Error for ModelError {}

/// Cooperative cancellation.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CancelToken {
    /// Create a token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation.
    pub fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// Streaming provider.
pub trait Provider {
    /// Stable provider id.
    fn id(&self) -> &str;
    /// Advertised capabilities.
    fn capabilities(&self) -> ProviderCapabilities;
    /// Begin a stream. The returned iterator checks cancellation per event.
    fn stream(
        &self,
        request: &ModelRequest,
        cancel: CancelToken,
    ) -> Result<EventStream, ModelError>;
}

/// Bounded, cancellation-aware stream.
#[derive(Debug)]
pub struct EventStream {
    events: VecDeque<Result<StreamEvent, ModelError>>,
    cancel: CancelToken,
}

impl EventStream {
    /// Construct from scripted events.
    #[must_use]
    pub fn new(events: Vec<Result<StreamEvent, ModelError>>, cancel: CancelToken) -> Self {
        Self {
            events: events.into(),
            cancel,
        }
    }
}

impl Iterator for EventStream {
    type Item = Result<StreamEvent, ModelError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.cancel.is_cancelled() {
            return Some(Err(ModelError::Cancelled));
        }
        match self.events.pop_front() {
            Some(Ok(StreamEvent::TextDelta { text })) if text.len() > MAX_CHUNK_BYTES => {
                Some(Err(ModelError::ChunkTooLarge))
            }
            Some(Ok(event)) => Some(Ok(event)),
            Some(Err(error)) => Some(Err(error)),
            None => None,
        }
    }
}

/// Deterministic scripted provider.
#[derive(Debug, Default)]
pub struct MockProvider {
    id: String,
    capabilities: Option<ProviderCapabilities>,
    script: Vec<Result<StreamEvent, ModelError>>,
    calls: std::sync::atomic::AtomicUsize,
}

impl MockProvider {
    /// Create a mock provider.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: ProviderCapabilities,
        script: Vec<Result<StreamEvent, ModelError>>,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities: Some(capabilities),
            script,
            calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    /// Number of stream calls.
    #[must_use]
    pub fn calls(&self) -> usize {
        self.calls.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Provider for MockProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities.clone().unwrap_or(ProviderCapabilities {
            streaming: true,
            structured: false,
            tools: false,
            max_context: 8_192,
            trust: TrustClass::Local,
        })
    }

    fn stream(
        &self,
        request: &ModelRequest,
        cancel: CancelToken,
    ) -> Result<EventStream, ModelError> {
        request.validate()?;
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(EventStream::new(self.script.clone(), cancel))
    }
}

/// Explicit consent to send source to a remote provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentRecord {
    /// Provider the consent applies to.
    pub provider_id: String,
    /// Short purpose string.
    pub purpose: String,
    /// Whether consent was granted.
    pub granted: bool,
}

impl ConsentRecord {
    /// Validate the record.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.provider_id.is_empty()
            || self.provider_id.len() > 64
            || self.purpose.is_empty()
            || self.purpose.len() > 256
        {
            return Err(ModelError::InvalidRequest);
        }
        Ok(())
    }
}

/// Token usage accumulator.
#[derive(Debug, Default)]
pub struct UsageMeter {
    entries: BTreeMap<(String, String), (u64, u64)>,
}

impl UsageMeter {
    /// Record usage with checked arithmetic.
    pub fn record(
        &mut self,
        provider: &str,
        model: &str,
        input: u64,
        output: u64,
    ) -> Result<(), ModelError> {
        let entry = self
            .entries
            .entry((provider.to_string(), model.to_string()))
            .or_insert((0, 0));
        entry.0 = entry
            .0
            .checked_add(input)
            .ok_or(ModelError::InvalidRequest)?;
        entry.1 = entry
            .1
            .checked_add(output)
            .ok_or(ModelError::InvalidRequest)?;
        Ok(())
    }

    /// Read usage for one provider/model pair.
    #[must_use]
    pub fn get(&self, provider: &str, model: &str) -> Option<(u64, u64)> {
        self.entries
            .get(&(provider.to_string(), model.to_string()))
            .copied()
    }
}

/// Provider registry with explicit routing and consent enforcement.
#[derive(Default)]
pub struct ProviderRegistry {
    providers: BTreeMap<String, Box<dyn Provider>>,
    fallbacks: BTreeMap<String, String>,
    allow_same_trust_fallback: bool,
}

impl ProviderRegistry {
    /// Create an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a provider.
    pub fn register(&mut self, provider: Box<dyn Provider>) -> Result<(), ModelError> {
        let id = provider.id().to_string();
        if self.providers.contains_key(&id) {
            return Err(ModelError::InvalidRequest);
        }
        self.providers.insert(id, provider);
        Ok(())
    }

    /// Configure a fallback. Cross-trust fallback is rejected unless both
    /// providers are in the same trust class and fallback was explicitly enabled.
    pub fn set_fallback(&mut self, from: &str, to: &str) -> Result<(), ModelError> {
        let from_trust = self
            .providers
            .get(from)
            .ok_or(ModelError::UnknownProvider)?
            .capabilities()
            .trust;
        let to_trust = self
            .providers
            .get(to)
            .ok_or(ModelError::UnknownProvider)?
            .capabilities()
            .trust;
        if from_trust != to_trust || !self.allow_same_trust_fallback {
            return Err(ModelError::CrossTrustFallbackDenied);
        }
        self.fallbacks.insert(from.to_string(), to.to_string());
        Ok(())
    }

    /// Allow same-trust fallback (still requires explicit `set_fallback`).
    pub fn allow_same_trust_fallback(&mut self) {
        self.allow_same_trust_fallback = true;
    }

    /// Start a stream, enforcing remote consent and explicit routing.
    pub fn stream(
        &self,
        provider_id: &str,
        request: &ModelRequest,
        consent: Option<&ConsentRecord>,
        cancel: CancelToken,
    ) -> Result<EventStream, ModelError> {
        let provider = self
            .providers
            .get(provider_id)
            .ok_or(ModelError::UnknownProvider)?;
        if provider.capabilities().trust == TrustClass::Remote {
            let consent = consent.ok_or(ModelError::ConsentRequired)?;
            consent.validate()?;
            if !consent.granted || consent.provider_id != provider_id {
                return Err(ModelError::ConsentRequired);
            }
        }
        provider.stream(request, cancel)
    }

    /// Provider capabilities.
    pub fn capabilities(&self, provider_id: &str) -> Result<ProviderCapabilities, ModelError> {
        self.providers
            .get(provider_id)
            .map(|provider| provider.capabilities())
            .ok_or(ModelError::UnknownProvider)
    }
}

/// Collect a bounded structured response and deserialize it.
pub fn complete_structured<T: DeserializeOwned>(
    provider: &dyn Provider,
    request: &ModelRequest,
    cancel: CancelToken,
) -> Result<T, ModelError> {
    if !provider.capabilities().structured {
        return Err(ModelError::InvalidRequest);
    }
    let mut text = String::new();
    for event in provider.stream(request, cancel)? {
        match event? {
            StreamEvent::TextDelta { text: delta } => {
                if text.len().saturating_add(delta.len()) > MAX_STRUCTURED_BYTES {
                    return Err(ModelError::ChunkTooLarge);
                }
                text.push_str(&delta);
            }
            StreamEvent::Done { .. } => break,
            StreamEvent::Started { .. } | StreamEvent::Usage { .. } => {}
        }
    }
    serde_json::from_str(&text).map_err(|_| ModelError::InvalidStructuredOutput)
}
