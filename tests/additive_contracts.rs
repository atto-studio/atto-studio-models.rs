//! Additive contract tests: boundaries and negative cases not covered by
//! `tests/models.rs`. Public API only.

use atto_studio_models::{
    complete_structured, CancelToken, ConsentRecord, EventStream, Message, MockProvider,
    ModelError, ModelRequest, Provider, ProviderCapabilities, ProviderRegistry, SecretString,
    StreamEvent, TrustClass, UsageMeter, MAX_CHUNK_BYTES, MAX_MESSAGES,
};
use serde::Deserialize;

fn request() -> ModelRequest {
    ModelRequest {
        model: "mock-1".into(),
        messages: vec![Message {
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
            text: "hello".into(),
        }),
        Ok(StreamEvent::Done {
            finish_reason: "stop".into(),
        }),
    ]
}

#[test]
fn request_validation_boundaries_are_exact() {
    // Model name: 128 accepted, 129 rejected; slash allowed, space rejected.
    let mut req = request();
    req.model = "a".repeat(128);
    assert!(req.validate().is_ok());
    req.model = "a".repeat(129);
    assert_eq!(req.validate().expect_err("129").code(), "invalid_request");
    req.model = "org/model:1.0".into();
    assert!(req.validate().is_ok());
    req.model = "bad model".into();
    assert!(req.validate().is_err());
    // max_tokens: 1 and 100_000 accepted, 0 and 100_001 rejected.
    req = request();
    req.max_tokens = 1;
    assert!(req.validate().is_ok());
    req.max_tokens = 100_000;
    assert!(req.validate().is_ok());
    req.max_tokens = 100_001;
    assert!(req.validate().is_err());
    // Message count: exactly MAX_MESSAGES accepted, +1 rejected.
    req = request();
    req.messages = vec![
        Message {
            role: "user".into(),
            content: "x".into(),
        };
        MAX_MESSAGES
    ];
    assert!(req.validate().is_ok());
    req.messages.push(Message {
        role: "user".into(),
        content: "x".into(),
    });
    assert!(req.validate().is_err());
    // Message content: exactly MAX_CHUNK_BYTES accepted, +1 rejected.
    req = request();
    req.messages[0].content = "x".repeat(MAX_CHUNK_BYTES);
    assert!(req.validate().is_ok());
    req.messages[0].content = "x".repeat(MAX_CHUNK_BYTES + 1);
    assert!(req.validate().is_err());
    // Role "tool" is not a request role (only system/user/assistant).
    req = request();
    req.messages[0].role = "tool".into();
    assert!(req.validate().is_err());
    // Empty message content is allowed (only length is bounded).
    req = request();
    req.messages[0].content = String::new();
    assert!(req.validate().is_ok());
}

#[test]
fn consent_record_boundaries_and_granted_false() {
    // provider_id 64 / purpose 256 accepted; +1 rejected; empty purpose rejected.
    let ok = ConsentRecord {
        provider_id: "p".repeat(64),
        purpose: "p".repeat(256),
        granted: true,
    };
    assert!(ok.validate().is_ok());
    assert!(ConsentRecord {
        provider_id: "p".repeat(65),
        purpose: "x".into(),
        granted: true,
    }
    .validate()
    .is_err());
    assert!(ConsentRecord {
        provider_id: "p".into(),
        purpose: "p".repeat(257),
        granted: true,
    }
    .validate()
    .is_err());
    assert!(ConsentRecord {
        provider_id: "p".into(),
        purpose: String::new(),
        granted: true,
    }
    .validate()
    .is_err());
    // granted=false for a remote provider is consent_required, not a success.
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "remote",
            caps(TrustClass::Remote, false),
            script(),
        )))
        .expect("register");
    let denied = ConsentRecord {
        provider_id: "remote".into(),
        purpose: "review".into(),
        granted: false,
    };
    assert_eq!(
        registry
            .stream("remote", &request(), Some(&denied), CancelToken::new())
            .expect_err("not granted")
            .code(),
        "consent_required"
    );
    // A malformed consent record for a remote provider fails validation first.
    let malformed = ConsentRecord {
        provider_id: "remote".into(),
        purpose: String::new(),
        granted: true,
    };
    assert_eq!(
        registry
            .stream("remote", &request(), Some(&malformed), CancelToken::new())
            .expect_err("malformed consent")
            .code(),
        "invalid_request"
    );
    // Local providers ignore consent entirely (None and wrong-provider both ok).
    let mut local_registry = ProviderRegistry::new();
    local_registry
        .register(Box::new(MockProvider::new(
            "local",
            caps(TrustClass::Local, false),
            script(),
        )))
        .expect("register local");
    assert!(local_registry
        .stream("local", &request(), None, CancelToken::new())
        .is_ok());
    let wrong = ConsentRecord {
        provider_id: "other".into(),
        purpose: "x".into(),
        granted: false,
    };
    assert!(local_registry
        .stream("local", &request(), Some(&wrong), CancelToken::new())
        .is_ok());
}

#[test]
fn usage_meter_overflow_and_isolation() {
    let mut meter = UsageMeter::default();
    meter.record("mock", "m1", u64::MAX, 1).expect("max input");
    // Checked arithmetic: overflow is rejected and the stored entry is unchanged.
    assert_eq!(
        meter
            .record("mock", "m1", 1, 0)
            .expect_err("overflow")
            .code(),
        "invalid_request"
    );
    assert_eq!(meter.get("mock", "m1"), Some((u64::MAX, 1)));
    assert_eq!(
        meter
            .record("mock", "m1", 0, u64::MAX)
            .expect_err("output overflow")
            .code(),
        "invalid_request"
    );
    assert_eq!(meter.get("mock", "m1"), Some((u64::MAX, 1)));
    // Provider/model pairs are isolated; zero increments are accepted.
    meter.record("mock", "m2", 0, 0).expect("zero");
    assert_eq!(meter.get("mock", "m2"), Some((0, 0)));
    assert_eq!(meter.get("other", "m1"), None);
}

#[test]
fn event_stream_chunk_boundary_empty_and_pre_cancelled() {
    // Exactly MAX_CHUNK_BYTES is accepted; +1 is rejected (existing test only +1).
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, false),
        vec![Ok(StreamEvent::TextDelta {
            text: "x".repeat(MAX_CHUNK_BYTES),
        })],
    );
    let mut stream = provider
        .stream(&request(), CancelToken::new())
        .expect("stream");
    assert!(stream.next().expect("max chunk").is_ok());
    // An empty script yields None immediately.
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), vec![]);
    let mut stream = provider
        .stream(&request(), CancelToken::new())
        .expect("stream");
    assert!(stream.next().is_none());
    // A token cancelled before the first next() yields Cancelled, not the event.
    let cancel = CancelToken::new();
    cancel.cancel();
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), script());
    let mut stream = provider.stream(&request(), cancel.clone()).expect("stream");
    assert_eq!(
        stream
            .next()
            .expect("cancelled")
            .expect_err("cancelled")
            .code(),
        "cancelled"
    );
    // Clones share cancellation state.
    assert!(cancel.is_cancelled());
    let fresh = CancelToken::new();
    assert!(!fresh.is_cancelled());
    fresh.cancel();
    assert!(fresh.is_cancelled());
    // EventStream::new directly: an oversized delta is rejected on iteration.
    let mut direct = EventStream::new(
        vec![Ok(StreamEvent::TextDelta {
            text: "x".repeat(MAX_CHUNK_BYTES + 1),
        })],
        CancelToken::new(),
    );
    assert_eq!(
        direct
            .next()
            .expect("direct")
            .expect_err("too large")
            .code(),
        "chunk_too_large"
    );
}

#[derive(Debug, Deserialize, PartialEq)]
struct Answer {
    answer: u32,
}

#[test]
fn structured_completion_split_deltas_done_early_and_oversized() {
    // Deltas are concatenated across chunks before parsing.
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, true),
        vec![
            Ok(StreamEvent::TextDelta {
                text: r#"{"an"#.into(),
            }),
            Ok(StreamEvent::TextDelta {
                text: r#"swer":7}"#.into(),
            }),
            Ok(StreamEvent::Done {
                finish_reason: "stop".into(),
            }),
        ],
    );
    assert_eq!(
        complete_structured::<Answer>(&provider, &request(), CancelToken::new()).expect("split"),
        Answer { answer: 7 }
    );
    // Done stops collection: trailing garbage after Done is ignored.
    let provider = MockProvider::new(
        "mock",
        caps(TrustClass::Local, true),
        vec![
            Ok(StreamEvent::TextDelta {
                text: r#"{"answer":1}"#.into(),
            }),
            Ok(StreamEvent::Done {
                finish_reason: "stop".into(),
            }),
            Ok(StreamEvent::TextDelta {
                text: "garbage".into(),
            }),
        ],
    );
    assert_eq!(
        complete_structured::<Answer>(&provider, &request(), CancelToken::new()).expect("done"),
        Answer { answer: 1 }
    );
    // A provider without structured capability is rejected before streaming.
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), script());
    assert_eq!(
        complete_structured::<Answer>(&provider, &request(), CancelToken::new())
            .expect_err("not structured")
            .code(),
        "invalid_request"
    );
    // Accumulated output over MAX_STRUCTURED_BYTES is chunk_too_large, even
    // though each individual delta is within MAX_CHUNK_BYTES.
    let mut events: Vec<Result<StreamEvent, ModelError>> = (0..17)
        .map(|_| {
            Ok(StreamEvent::TextDelta {
                text: "x".repeat(MAX_CHUNK_BYTES),
            })
        })
        .collect();
    events.push(Ok(StreamEvent::Done {
        finish_reason: "stop".into(),
    }));
    let provider = MockProvider::new("mock", caps(TrustClass::Local, true), events);
    assert_eq!(
        complete_structured::<Answer>(&provider, &request(), CancelToken::new())
            .expect_err("oversized structured")
            .code(),
        "chunk_too_large"
    );
}

#[test]
fn registry_fallback_unknown_invalid_request_not_counted_and_serde() {
    let mut registry = ProviderRegistry::new();
    registry
        .register(Box::new(MockProvider::new(
            "a",
            caps(TrustClass::Local, false),
            script(),
        )))
        .expect("a");
    // Fallback to an unregistered provider is unknown_provider.
    assert_eq!(
        registry
            .set_fallback("a", "missing")
            .expect_err("unknown to")
            .code(),
        "unknown_provider"
    );
    assert_eq!(
        registry
            .set_fallback("missing", "a")
            .expect_err("unknown from")
            .code(),
        "unknown_provider"
    );
    // An invalid request is rejected before the provider counts a call.
    let provider = MockProvider::new("mock", caps(TrustClass::Local, false), script());
    let mut invalid = request();
    invalid.max_tokens = 0;
    assert!(provider.stream(&invalid, CancelToken::new()).is_err());
    assert_eq!(provider.calls(), 0);
    // Default MockProvider advertises the documented Local fallback capabilities.
    let default_provider = MockProvider::default();
    assert_eq!(default_provider.id(), "");
    assert_eq!(default_provider.capabilities().trust, TrustClass::Local);
    assert_eq!(default_provider.capabilities().max_context, 8_192);
    // Serde: deny_unknown_fields on requests/capabilities; round-trip works.
    assert!(serde_json::from_str::<ModelRequest>(
        r#"{"model":"m","messages":[],"max_tokens":1,"stream":false,"extra":1}"#
    )
    .is_err());
    let caps_json = serde_json::to_string(&caps(TrustClass::Remote, true)).expect("encode caps");
    let decoded: ProviderCapabilities = serde_json::from_str(&caps_json).expect("decode caps");
    assert_eq!(decoded, caps(TrustClass::Remote, true));
    // SecretString: empty secret still redacts; equality is by value.
    assert_eq!(format!("{}", SecretString::new("")), "[REDACTED]");
    assert_eq!(SecretString::new("a"), SecretString::new("a"));
    assert_ne!(SecretString::new("a"), SecretString::new("b"));
    // Scripted with None yields nothing.
    let mut scripted = atto_studio_models::Scripted::default();
    assert_eq!(scripted.next(), None);
}
