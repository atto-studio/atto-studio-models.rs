# Additive notes — atto-studio-models

Branch: `additive-tests-docs-2026-12-20` (from `main`).

## What was added

- `tests/additive_contracts.rs` — 6 integration tests using only the public
  API, covering cases not exercised by `tests/models.rs`:
  - Exact `ModelRequest::validate` boundaries: model name 128/129, slash
    allowed / space rejected, `max_tokens` 1 and 100_000 accepted,
    100_001 rejected, message count `MAX_MESSAGES` / `+1`, content
    `MAX_CHUNK_BYTES` / `+1`, role `tool` rejected, empty content allowed.
  - `ConsentRecord` boundaries (provider_id 64/65, purpose 256/257, empty
    purpose), `granted: false` for a remote provider, malformed consent
    failing validation first, and local providers ignoring consent entirely.
  - `UsageMeter` checked-arithmetic overflow leaving the stored entry
    unchanged, and provider/model isolation.
  - `EventStream` chunk boundary at exactly `MAX_CHUNK_BYTES`, empty scripts,
    pre-cancelled tokens, shared cancellation across clones, and direct
    `EventStream::new` construction.
  - `complete_structured`: split deltas concatenated before parsing, `Done`
    stopping collection (trailing garbage ignored), non-structured providers
    rejected, and accumulated output over `MAX_STRUCTURED_BYTES` rejected
    even when each delta is within `MAX_CHUNK_BYTES`.
  - Fallback to unregistered providers (`unknown_provider`), invalid requests
    not counting as provider calls, `MockProvider::default()` fallback
    capabilities, `deny_unknown_fields` serde rejection, and `SecretString`
    redaction/equality.
- This document.

No existing file was modified and no dependency was added.

## Remaining gaps

- Windows builds/tests: **NOT_EXECUTED** — no Windows runner is configured;
  only Linux CI has passed. Do not claim Windows support.
- Licensing: **pending** — no `LICENSE` file exists; public visibility is not
  a license grant.
- Publishing: `publish = false` in `Cargo.toml`; nothing is published.
- No live provider clients, credential flows, or network calls are
  implemented; network integration is NOT_EXECUTED. All tests use
  deterministic mock providers.
- No `.atto` fixture was added: this repo has no `.atto` files and no Atto
  syntax to exercise, so `fixtures/additive/` was skipped. The crate is a
  Rust provider-adapter library, not an Atto-language consumer.

## Future work

1. Add a Windows CI runner (x86-64 and ARM64) and record VERIFIED /
   NOT_EXECUTED evidence per platform before claiming Windows support.
2. Decide and add a license (`LICENSE` file plus `license` metadata) and a
   private vulnerability-disclosure channel.
3. Add a real (opt-in, credential-gated) provider integration test harness
   that is skipped by default, plus a test that `complete_structured`
   propagates a mid-stream provider error instead of parsing partial text.
