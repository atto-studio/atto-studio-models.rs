# atto-studio-models.rs architecture

Status: design notes for the current prototype. The README remains the
authority on scope.

## Role in the workspace

The models crate provides the deterministic stand-in for a real model
provider. Everything downstream (harness, code, integration) is tested
without network, seeds or tokens because proposals come from `Scripted`.

## The type

```rust
pub struct Scripted(pub Option<String>);

impl Iterator for Scripted {
    type Item = String;
    fn next(&mut self) -> Option<String> { self.0.take() }
}
```

`Scripted` is an `Iterator<Item = String>` that yields at most one item:

- `Scripted(Some(text))` yields `text` exactly once, then `None` forever.
- `Scripted(None)` is exhausted immediately.
- An empty `String` is a real item, not exhaustion — `Some(String::new())`
  yields `Some("")` first.

## Why an iterator and not a function

The harness signature is `propose(model: &mut impl Iterator<Item = String>,
...)`. Anything that satisfies that trait can drive the loop: a scripted
model in tests, a real provider client later, `std::iter::repeat_with` for
budget tests. The contract this crate pins is precisely that trait
conformance — `tests/contract.rs` proves `Scripted` works through the
ordinary `collect()` path, which is the same path the harness uses.

## Exhaustion is stable

`Option::take` semantics guarantee that calling `next` after exhaustion keeps
returning `None`. Consumers may therefore poll a model without tracking
whether it is spent; the harness's `Stop::Empty` is derived from the iterator,
never from a separate flag.

## Design rules

- **No dependencies.** The crate sits at the foundation layer next to
  protocol, sandbox and agent.
- **Payloads are opaque.** Unicode, whitespace and newlines survive
  untouched; the crate never inspects or trims text.
- **One item per model.** Multi-item scripts are a future concern (a real
  provider is a stream); the prototype keeps the loop's termination story
  simple — one proposal, then `Empty`.

## Consumers

- `atto-harness.rs` — the `model` parameter of `propose`.
- `atto-code.rs` — wraps input text in a `Scripted` model for `preview`.
- `atto-studio-integration.rs` — drives full sessions.