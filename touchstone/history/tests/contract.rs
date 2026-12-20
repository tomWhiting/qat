use touchstone::Source;
use touchstone_history::Snapshot;

const PATH: &str = "2026/12/19/235956.md";

#[test]
fn a_partial_character_or_missing_end_is_never_a_selection() {
    let worker = Snapshot {
        revision: "D",
        path: PATH,
        body: include_str!("../../fixtures/D.md"),
    };
    let offset = worker.body.find('—').expect("fixture includes an em dash");
    for bytes in [offset..offset + 1, 0..worker.body.len() + 1] {
        let source = Source {
            revision: "D",
            path: PATH,
            bytes: Some(bytes),
        };
        assert_eq!(worker.select(&source), None);
    }
}
