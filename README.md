# atto-studio-models.rs

Model provider adapters for [Atto Studio](https://github.com/atto-studio).

> Status: local hardened scaffold of model provider adapters, verified against deterministic mock streaming providers. Nothing is published; Linux CI passed on GitHub Actions; Windows and other non-host platforms are NOT_EXECUTED.

## Implementation status

- Provider abstraction with deterministic `MockProvider` streaming and bounded chunks/structured responses.
- Compatibility `Scripted` one-shot iterator provider from the earlier prototype contract (no network access or credentials).
- `SecretString` redacts credentials from `Debug`/`Display`; structured errors avoid echoing secrets.
- Explicit remote-transmission consent gate and fail-closed fallback policy.
- Usage metering with recorded token/request counts from mock streams.

## Build and test

Use a current stable Rust toolchain (verified with rustc/cargo 1.98.0):

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

## Verification record

- Date: 2026-12-20
- Platform: macOS 26.6.2 arm64 (Apple Silicon)
- Toolchain: rustc 1.98.0 (88d9e12ae 2026-08-18), cargo 1.98.0 (797e8a9bc 2026-08-05)
- Implementation revision: `a68abccbdcf310efb66699b0be4e65824f4f1aac` (this README status update is the following documentation-only commit)
- Source audit: no `LICENSE` file added (licensing pending); `#![forbid(unsafe_code)]`; crate lints deny `clippy::all` and `missing_docs`; shell-interpolation greps clean; `src` has no `unwrap`/`expect` (test code uses `expect` only in tests).
- Evidence labels: `VERIFIED` = command executed locally with the stated outcome; `FAILED` = executed and failed (none at final verification); `NOT_EXECUTED` = not run or not available.

| Check | Outcome |
| --- | --- |
| Formatting: `cargo fmt --all -- --check` | VERIFIED (pass) |
| Lints: `cargo clippy --all-targets --all-features -- -D warnings` | VERIFIED (pass) |
| Tests: `cargo test --all-targets --all-features` | VERIFIED (15 passed, 0 failed) |
| GitHub Actions CI on `ubuntu-latest` | VERIFIED (run 50700534185 passed for revision `0f568bdd6b6d66982aefed6aa95a047e172272a4`) |
| Windows builds/tests | NOT_EXECUTED (no Windows runner configured) |

## Known limitations and non-claims

- No live model provider clients, credentials flows or network calls are implemented; network integration is NOT_EXECUTED.
- No model training is performed by this crate.
- Linux CI passed on GitHub Actions; Windows and other non-host platforms are NOT_EXECUTED.


## Scope and ownership

Normalizes inference APIs; no model training.

## Planned capabilities

- Local Ores and remote providers, streaming and structured calls.
- Capability discovery and usage accounting.

## Security and correctness requirements

Explicit consent for remote source transmission; redact keys; no silent provider fallback across trust boundaries. Fail closed on invalid input or missing authorization. Record actionable errors without secrets.

## Initial acceptance criteria

Mock streaming provider; test cancellation, malformed events and rate limits. Record exact source revisions, commands, platform and actual outcomes; distinguish VERIFIED, FAILED and NOT_EXECUTED.

## Dependencies and integration

- [Desktop IDE](https://github.com/atto-studio/atto-studio.rs)
- [Harness](https://github.com/atto-studio/atto-harness.rs)
- [Agent runtime](https://github.com/atto-studio/atto-agent.rs)
- [Internal protocol](https://github.com/atto-studio/atto-studio-protocol.rs)
- [Atto language and tooling](https://github.com/atto-lang): canonical syntax and upstream compiler services.

Links identify integration boundaries, not released dependencies. Pin compatible revisions once interfaces exist.

## Roadmap

1. Define architecture, interfaces and threat model.
2. Create minimal buildable scaffolding and deterministic fixtures.
3. Implement acceptance criteria and negative tests.
4. Qualify applicable macOS, Linux and Windows targets, including ARM64 and x86-64, before claiming support.

## Contributing and licensing

Use focused pull requests with reproducible evidence. Do not commit secrets or private source. Report suspected vulnerabilities privately to maintainers rather than publishing exploit details. License selection and a dedicated disclosure channel remain pending; public visibility is not a license grant.
