#![forbid(unsafe_code)]

/// A local, deterministic provider for exercising the edit path.
pub struct Scripted(pub Option<String>);

impl Iterator for Scripted {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        self.0.take()
    }
}

#[test]
fn emits_once() {
    let mut model = Scripted(Some("edit".into()));
    assert_eq!(model.next().as_deref(), Some("edit"));
    assert_eq!(model.next(), None);
}
