//! External contract tests for the scripted model provider.
//!
//! `Scripted` is the deterministic stand-in for a real model: it exists so
//! the harness and every downstream crate can be tested without network,
//! seeds or tokens. These tests pin the iterator contract from outside.

use atto_studio_models::Scripted;

#[test]
fn scripted_emits_exactly_one_item() {
    let mut model = Scripted(Some("only".into()));
    assert_eq!(model.next().as_deref(), Some("only"));
    assert!(model.next().is_none());
    // Exhaustion is stable: further calls keep returning None.
    assert!(model.next().is_none());
}

#[test]
fn empty_scripted_model_is_immediately_exhausted() {
    let mut model = Scripted(None);
    assert!(model.next().is_none());
}

#[test]
fn empty_string_is_a_real_item() {
    // "" is a scripted edit, not exhaustion; None means "no more proposals".
    let mut model = Scripted(Some(String::new()));
    assert_eq!(model.next().as_deref(), Some(""));
    assert!(model.next().is_none());
}

#[test]
fn adapts_to_standard_iterator_consumers() {
    // The harness accepts `impl Iterator<Item = String>`; prove Scripted
    // works through the ordinary collect() path.
    let model = Scripted(Some("a".into()));
    let collected: Vec<String> = model.collect();
    assert_eq!(collected, vec!["a".to_owned()]);
}

#[test]
fn unicode_and_whitespace_survive() {
    let payload = " 提案 — 100% ✓\n";
    let mut model = Scripted(Some(payload.to_owned()));
    assert_eq!(model.next().as_deref(), Some(payload));
}
