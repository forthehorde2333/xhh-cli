use xiaoheihe_search::output::{human_limit, truncate_note, HUMAN_PRINT_LIMIT};

#[test]
fn human_limit_caps_at_default() {
    assert_eq!(human_limit(3), 3);
    assert_eq!(human_limit(20), 20);
    assert_eq!(human_limit(21), HUMAN_PRINT_LIMIT);
    assert_eq!(human_limit(0), 0);
}

#[test]
fn truncate_note_reports_remaining_and_file() {
    assert_eq!(truncate_note(3, 3, "results.json"), None);
    assert_eq!(truncate_note(20, 20, "results.json"), None);
    let note = truncate_note(20, 35, "results.json").unwrap();
    assert!(note.contains("15"), "{}", note);
    assert!(note.contains("results.json"), "{}", note);
    let cnote = truncate_note(20, 47, "comments.json").unwrap();
    assert!(cnote.contains("27"), "{}", cnote);
}
