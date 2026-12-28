//! Integration tests for model provider adapters.

use atto_studio_models::{
    complete_structured, CancelToken, ConsentRecord, MockProvider, ModelError, ModelRequest,
    Provider, ProviderCapabilities, ProviderRegistry, SecretString, StreamEvent, TrustClass,
    UsageMeter,
};
use serde::Deserialize;

fn request() -> ModelRequest {
    ModelRequest {
        model: "mock-1".into(),
        messages: vec![atto_studio_models::Message {
            role: "user".into(),
            content: "hello".into(),
        }],
        max_tokens: 256,
        stream: true,
    }
}

fn caps(trust: TrustClass, structured: bool) -> ProviderCapabilities {
    ProviderCapabilities {
        streaming: true,
        structured,
        tools: false,
        max_context: 8_192,
        trust,
    }
}

fn script() -> Vec<Result<StreamEvent, ModelError>> {
    vec![
        Ok(StreamEvent::Started {
            provider: "mock".into(),
            model: "mock-1".into(),
        }),
        Ok(StreamEvent::TextDelta {
            text: "hello ".into(),
        }),
        Ok(StreamEvent::TextDelta {
            text: "world".into(),
        }),
        Ok(StreamEvent::Usage {
            input: 3,
            output: 2,
        }),
        Ok(StreamEvent::Done {
            finish_reason: "stop".into(),
        }),
    ]
}

#[test]
fn streams_events_in_order() {
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), script());
    let events: Vec<StreamEvent> = provider
        .stream(&request(), CancelToken::new())
        .expect("stream")
        .map(|event| event.expect("event"))
        .collect();
    assert_eq!(events.len(), 5);
    assert!(matches!(events[1], StreamEvent::TextDelta { .. }));
    assert!(matches!(events[4], StreamEvent::Done { .. }));
}

#[test]
fn malformed_provider_event_fails_closed() {
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, false),
        vec![
            Ok(StreamEvent::TextDelta { text: "a".into() }),
            Err(ModelError::MalformedEvent),
        ],
    );
    let mut stream = provider
        .stream(&request(), CancelToken::new())
        .expect("stream");
    assert!(stream.next().expect("first").is_ok());
    assert_eq!(
        stream.next().expect("error").expect_err("error").code(),
        "malformed_event"
    );
}

#[test]
fn cancellation_stops_stream() {
    let cancel = CancelToken::new();
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), script());
    let mut stream = provider.stream(&request(), cancel.clone()).expect("stream");
    assert!(stream.next().is_some());
    cancel.cancel();
    assert_eq!(
        stream
            .next()
            .expect("cancelled")
            .expect_err("cancelled")
            .code(),
        "cancelled"
    );
}

#[test]
fn oversized_chunk_is_rejected() {
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, false),
        vec![Ok(StreamEvent::TextDelta {
            text: "x".repeat(atto_studio_models::MAX_CHUNK_BYTES + 1),
        })],
    );
    let mut stream = provider
        .stream(&request(), CancelToken::new())
        .expect("stream");
    assert_eq!(
        stream.next().expect("event").expect_err("too large").code(),
        "chunk_too_large"
    );
}

#[test]
fn rate_limit_is_surfaced_without_automatic_retry() {
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, false),
        vec![Err(ModelError::RateLimited {
            retry_after_ms: 250,
        })],
    );
    let mut stream = provider
        .stream(&request(), CancelToken::new())
        .expect("stream");
    assert_eq!(
        stream.next().expect("error").expect_err("rate").code(),
        "rate_limited"
    );
    assert_eq!(provider.calls(), 1);
}

#[test]
fn remote_provider_requires_explicit_consent() {
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "remote",
            caps(TrustClass::Remote, false),
            script(),
        )))
        .expect("register");
    let err = registry
        .stream("remote", &request(), None, CancelToken::new())
        .expect_err("consent");
    assert_eq!(err.code(), "consent_required");

    let wrong = ConsentRecord {
        provider_id: "other".into(),
        purpose: "code review".into(),
        granted: true,
    };
    assert_eq!(
        registry
            .stream("remote", &request(), Some(&wrong), CancelToken::new())
            .expect_err("wrong provider")
            .code(),
        "consent_required"
    );

    let consent = ConsentRecord {
        provider_id: "remote".into(),
        purpose: "code review".into(),
        granted: true,
    };
    assert!(registry
        .stream("remote", &request(), Some(&consent), CancelToken::new())
        .is_ok());
}

#[test]
fn cross_trust_fallback_is_denied() {
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "local",
            caps(TrustClass::Local, false),
            script(),
        )))
        .expect("local");
    registry
        .register(Box::new(MockProvider::new(
            "remote",
            caps(TrustClass::Remote, false),
            script(),
        )))
        .expect("remote");
    assert_eq!(
        registry
            .set_fallback("local", "remote")
            .expect_err("cross trust")
            .code(),
        "cross_trust_fallback_denied"
    );
}

#[test]
fn same_trust_fallback_requires_explicit_enablement() {
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "a",
            caps(TrustClass::Local, false),
            script(),
        )))
        .expect("a");
    registry
        .register(Box::new(MockProvider::new(
            "b",
            caps(TrustClass::Local, false),
            script(),
        )))
        .expect("b");
    assert!(registry.set_fallback("a", "b").is_err());
    registry.allow_same_trust_fallback();
    assert!(registry.set_fallback("a", "b").is_ok());
}

#[test]
fn secrets_are_redacted_in_debug_and_display() {
    let secret = SecretString::new("sk-live-super-secret");
    assert_eq!(format!("{secret:?}"), "[REDACTED]");
    assert_eq!(format!("{secret}"), "[REDACTED]");
    assert_eq!(secret.expose(), "sk-live-super-secret");
}

#[test]
fn usage_meter_accumulates() {
    let mut meter = UsageMeter::default();
    meter.record("mock", "mock-1", 3, 2).expect("record");
    meter.record("mock", "mock-1", 5, 7).expect("record");
    assert_eq!(meter.get("mock", "mock-1"), Some((8, 9)));
    assert_eq!(meter.get("mock", "other"), None);
}

#[derive(Debug, Deserialize, PartialEq)]
struct Answer {
    answer: u32,
}

#[test]
fn structured_completion_parses_and_rejects_invalid_output() {
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, true),
        vec![
            Ok(StreamEvent::TextDelta {
                text: r#"{"answer":42}"#.into(),
            }),
            Ok(StreamEvent::Done {
                finish_reason: "stop".into(),
            }),
        ],
    );
    let answer: Answer =
        complete_structured(&provider, &request(), CancelToken::new()).expect("structured");
    assert_eq!(answer, Answer { answer: 42 });

    let bad = MockProvider::new(
        "mock",
        caps(TrustClass::Local, true),
        vec![
            Ok(StreamEvent::TextDelta {
                text: "not json".into(),
            }),
            Ok(StreamEvent::Done {
                finish_reason: "stop".into(),
            }),
        ],
    );
    assert_eq!(
        complete_structured::<Answer>(&bad, &request(), CancelToken::new())
            .expect_err("invalid")
            .code(),
        "invalid_structured_output"
    );
}

#[test]
fn unknown_provider_and_invalid_request_are_rejected() {
    let registry = ProviderRegistry::new();
    assert_eq!(
        registry
            .stream("missing", &request(), None, CancelToken::new())
            .expect_err("unknown")
            .code(),
        "unknown_provider"
    );
    let mut invalid = request();
    invalid.messages.clear();
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), script());
    assert_eq!(
        provider
            .stream(&invalid, CancelToken::new())
            .expect_err("invalid")
            .code(),
        "invalid_request"
    );
}

#[test]
fn capabilities_are_discoverable() {
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "mock",
            caps(TrustClass::Local, true),
            script(),
        )))
        .expect("register");
    let capabilities = registry.capabilities("mock").expect("capabilities");
    assert!(capabilities.structured);
    assert_eq!(capabilities.trust, TrustClass::Local);
    assert_eq!(
        registry
            .capabilities("missing")
            .expect_err("missing")
            .code(),
        "unknown_provider"
    );
}

#[test]
fn duplicate_provider_registration_is_rejected() {
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "mock",
            caps(TrustClass::Local, false),
            script(),
        )))
        .expect("first");
    assert_eq!(
        registry
            .register(Box::new(MockProvider::new(
                "mock",
                caps(TrustClass::Local, false),
                script()
            )))
            .expect_err("duplicate")
            .code(),
        "invalid_request"
    );
}

#[test]
fn scripted_provider_emits_once() {
    let mut model = atto_studio_models::Scripted(Some("edit".into()));
    assert_eq!(model.next().as_deref(), Some("edit"));
    assert_eq!(model.next(), None);
}
