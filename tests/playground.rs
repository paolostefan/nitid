//! Guard tests for the browser playground.
//!
//! `playground/src/vocabulary.json` is the single source the CodeMirror mode
//! reads at runtime, so it must stay identical to the lexer's vocabulary.
//! Without this test, a new keyword would highlight as a plain identifier in
//! the playground and nowhere else.

use std::fs;

fn vocabulary() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/playground/src/vocabulary.json"
    );
    let text = fs::read_to_string(path).expect("read playground vocabulary");
    serde_json::from_str(&text).expect("playground vocabulary must be valid JSON")
}

fn strings(value: &serde_json::Value, field: &str) -> Vec<String> {
    value[field]
        .as_array()
        .unwrap_or_else(|| panic!("'{field}' must be an array"))
        .iter()
        .map(|item| {
            item.as_str()
                .unwrap_or_else(|| panic!("'{field}' must contain strings"))
                .to_string()
        })
        .collect()
}

#[test]
fn playground_keywords_match_the_lexer() {
    let expected: Vec<String> = nitid::lexer::keywords().map(str::to_string).collect();
    assert_eq!(
        strings(&vocabulary(), "keywords"),
        expected,
        "playground keywords drifted from lexer::KEYWORD_TABLE"
    );
}

#[test]
fn playground_types_match_the_lexer() {
    let expected: Vec<String> = nitid::lexer::TYPES.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        strings(&vocabulary(), "types"),
        expected,
        "playground types drifted from lexer::TYPES"
    );
}
