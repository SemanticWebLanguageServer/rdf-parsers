//! `parse_incremental` after an edit that changes the context of the text
//! after it: the result must not depend on the previous version.
//!
//! Turning `SELECT *` into `CONSTRUCT { ?s ?p ?o }` gives every token of the
//! `WHERE` clause another role.  The history of those roles may settle close
//! calls between repairs, but must not make the search repair text that
//! parses: delete the new template, or invent brackets around the rest.

use rdf_parsers::sparql::parser::{Lang, Rule, SyntaxKind};
use rdf_parsers::{IncrementalBias, PrevParseInfo, parse_incremental};

/// Byte offsets of the `Error` nodes of a parse of `text`, reusing `prev`.
fn errors(text: &str, prev: Option<&PrevParseInfo>) -> (Vec<usize>, PrevParseInfo) {
    let (parse, info) = parse_incremental(
        Rule::new(SyntaxKind::QueryUnit),
        text,
        prev,
        IncrementalBias::default(),
    );
    let errors = parse
        .syntax::<Lang>()
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::Error)
        .map(|n| usize::from(n.text_range().start()))
        .collect();
    (errors, info)
}

/// A query of 20 triple patterns, of which the one at `broken` (if any)
/// has a predicate cut short: `ex:` with nothing after it.
fn query(form: &str, broken: Option<usize>) -> String {
    let mut text = format!("PREFIX ex: <http://example.org/>\n{form} WHERE {{\n");
    for i in 0..20 {
        if Some(i) == broken {
            text.push_str("  ?s ex:\n");
        }
        text.push_str(&format!("  ?s ex:p{i} ?o{i} .\n"));
    }
    text.push('}');
    text
}

const CONSTRUCT: &str = "CONSTRUCT { ?s ?p ?o }";

#[test]
fn query_form_change_parses_as_a_fresh_parse_would() {
    let text = query(CONSTRUCT, Some(10));
    let (fresh, _) = errors(&text, None);
    let error_line = text.find("ex:\n").unwrap();
    assert!(
        !fresh.is_empty() && fresh.iter().all(|&at| at >= error_line),
        "a fresh parse reports only the cut-short pattern: {fresh:?}"
    );

    let previous = [
        // The same query a keystroke earlier, as a `SELECT`.
        query("SELECT *", Some(10)),
        // The same query without the error.
        query(CONSTRUCT, None),
        // Unrelated documents, opened in the same editor buffer before.
        "SELECT * WHERE { ?s ?p ?o }".to_string(),
        "PREFIX ex: <http://example.org/>\nSELECT * WHERE {\n  ?s ex:p0 ?o0 .\n  ?s ex:\n}"
            .to_string(),
    ];
    for before in previous {
        let (_, prev) = errors(&before, None);
        let (incremental, _) = errors(&text, Some(&prev));
        assert_eq!(incremental, fresh, "after:\n{before}");
    }
}
