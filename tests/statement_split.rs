//! Statement splits (`SplitScope`): a new pair typed after a `;` must not
//! make the repair start a new statement or triple pattern, in Turtle, in a
//! TriG graph block and in a SPARQL basic graph pattern.
//!
//! The previous version is valid.  The user starts a new pair after the `;`
//! and has typed only its predicate.  Inserting `.` after the `;` is the
//! cheapest repair, but it moves the next pair to the new name as its
//! subject.  `SplitScope::Unit` (rdf-parsers 0.6.0) only charges for that
//! in Turtle, where the statement is a top-level unit; `SplitScope::Subtree`
//! charges for it wherever the two tokens around the split shared a rule
//! node, so it also holds inside a graph block and a group pattern.

use rdf_parsers::{ParseOptions, PrevParseInfo, SplitScope, parse_incremental_with};

fn options(split: SplitScope) -> ParseOptions {
    ParseOptions {
        split,
        ..Default::default()
    }
}

/// The first node kind among `word`'s ancestors that is in `kinds`.
fn ancestor<L: rowan::Language>(root: &rowan::SyntaxNode<L>, word: &str, kinds: &[&str]) -> Option<String>
where
    L::Kind: std::fmt::Debug,
{
    let token = root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.text() == word)?;
    token
        .parent_ancestors()
        .map(|n| format!("{:?}", n.kind()))
        .find(|k| kinds.contains(&k.as_str()))
}

/// The text of the first `kind` node above `word`.
fn enclosing<L: rowan::Language>(root: &rowan::SyntaxNode<L>, word: &str, kind: &str) -> String
where
    L::Kind: std::fmt::Debug,
{
    root.descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.text() == word)
        .and_then(|t| t.parent_ancestors().find(|n| format!("{:?}", n.kind()) == kind))
        .map(|n| n.text().to_string())
        .unwrap_or_default()
}

macro_rules! lang {
    ($lang:ident, $root:ident) => {
        |text: &str, prev: Option<&PrevParseInfo>, split: SplitScope| {
            use rdf_parsers::$lang::{Lang, Rule, SyntaxKind};
            let (p, info) = parse_incremental_with(Rule::new(SyntaxKind::$root), text, prev, options(split));
            (p.syntax::<Lang>(), p.errors.len(), info)
        }
    };
}

const TTL_BEFORE: &str = "@prefix ex: <http://e/> .\n@prefix foaf: <http://f/> .\n\
                          ex:Alice a foaf:Person ;\n  foaf:knows ex:Bob .\n";
const TTL_AFTER: &str = "@prefix ex: <http://e/> .\n@prefix foaf: <http://f/> .\n\
                         ex:Alice a foaf:Person ;\n  foaf:age\n  foaf:knows ex:Bob .\n";

const TRIG_BEFORE: &str = "@prefix ex: <http://e/> .\n@prefix foaf: <http://f/> .\n\
                           ex:g {\n  ex:Alice a foaf:Person ;\n    foaf:knows ex:Bob .\n}\n";
const TRIG_AFTER: &str = "@prefix ex: <http://e/> .\n@prefix foaf: <http://f/> .\n\
                          ex:g {\n  ex:Alice a foaf:Person ;\n    foaf:age\n    foaf:knows ex:Bob .\n}\n";

const RQ_BEFORE: &str = "PREFIX foaf: <http://f/>\nSELECT * WHERE {\n  ?alice a foaf:Person ;\n    foaf:knows ?bob .\n}\n";
const RQ_AFTER: &str =
    "PREFIX foaf: <http://f/>\nSELECT * WHERE {\n  ?alice a foaf:Person ;\n    ?age\n    foaf:knows ?bob .\n}\n";

const TTL_ROLES: &[&str] = &["Subject", "Verb", "Object", "Error"];
const RQ_ROLES: &[&str] = &["Subject1", "VerbPath", "VerbSimple", "ObjectPath", "Error"];

#[test]
fn turtle_new_predicate_stays_in_the_statement_with_either_scope() {
    let parse = lang!(turtle, TurtleDoc);
    for split in [SplitScope::Unit, SplitScope::Subtree] {
        let (_, _, prev) = parse(TTL_BEFORE, None, split);
        let (root, _, _) = parse(TTL_AFTER, Some(&prev), split);
        assert_eq!(ancestor(&root, "foaf:age", TTL_ROLES).as_deref(), Some("Verb"), "{split:?}");
        assert!(enclosing(&root, "foaf:knows", "Statement").contains("ex:Alice"), "{split:?}");
    }
}

#[test]
fn trig_new_predicate_stays_in_the_statement_inside_a_graph() {
    let parse = lang!(trig, TrigDoc);
    let (_, _, prev) = parse(TRIG_BEFORE, None, SplitScope::Subtree);
    let (root, _, _) = parse(TRIG_AFTER, Some(&prev), SplitScope::Subtree);
    assert_eq!(ancestor(&root, "foaf:age", TTL_ROLES).as_deref(), Some("Verb"));
    assert!(enclosing(&root, "foaf:knows", "Triples").contains("ex:Alice"));

    // The unit scope, kept for comparison: the graph block is one unit, so
    // the split is free there and `foaf:age` becomes a subject.
    let (_, _, prev) = parse(TRIG_BEFORE, None, SplitScope::Unit);
    let (root, _, _) = parse(TRIG_AFTER, Some(&prev), SplitScope::Unit);
    assert_eq!(ancestor(&root, "foaf:age", TTL_ROLES).as_deref(), Some("Subject"));
}

#[test]
fn sparql_new_predicate_stays_in_the_triple_pattern() {
    let parse = lang!(sparql, QueryUnit);
    let (_, _, prev) = parse(RQ_BEFORE, None, SplitScope::Subtree);
    let (root, _, _) = parse(RQ_AFTER, Some(&prev), SplitScope::Subtree);
    let role = ancestor(&root, "?age", RQ_ROLES);
    assert!(matches!(role.as_deref(), Some("VerbSimple" | "VerbPath")), "?age: {role:?}");
    assert!(enclosing(&root, "foaf:knows", "TriplesSameSubjectPath").contains("?alice"));

    // The unit scope: the whole query is one unit.
    let (_, _, prev) = parse(RQ_BEFORE, None, SplitScope::Unit);
    let (root, _, _) = parse(RQ_AFTER, Some(&prev), SplitScope::Unit);
    assert_eq!(ancestor(&root, "?age", RQ_ROLES).as_deref(), Some("Subject1"));
}

/// Types `pair` one character at a time before `next` in `before`, each
/// version parsed with the history of the one before.  Once `name` is whole
/// it must have the role `verb`, and `next`'s first word must stay in a
/// `statement` node with `subject` throughout.
fn type_pair_before<L: rowan::Language>(
    parse: impl Fn(&str, Option<&PrevParseInfo>, SplitScope) -> (rowan::SyntaxNode<L>, usize, PrevParseInfo),
    roles: &[&str],
    (before, next, pair): (&str, &str, &str),
    (name, verb, statement, subject): (&str, &[&str], &str, &str),
) where
    L::Kind: std::fmt::Debug,
{
    let split = SplitScope::Subtree;
    let at = before.find(next).unwrap();
    let (_, _, mut prev) = parse(before, None, split);
    let mut text = before.to_string();
    let first = next.split_whitespace().next().unwrap();
    for (i, c) in pair.char_indices() {
        text.insert(at + i, c);
        let (root, _, info) = parse(&text, Some(&prev), split);
        let typed = &text[at..at + i + c.len_utf8()];
        if typed.contains(name) {
            let role = ancestor(&root, name, roles);
            assert!(role.as_deref().is_some_and(|r| verb.contains(&r)), "{name} after typing {typed:?}: {role:?}");
        }
        let held = enclosing(&root, first, statement);
        assert!(held.contains(subject), "after typing {typed:?}, {first} left {subject}: {held:?}");
        prev = info;
    }
}

#[test]
fn trig_pair_typed_in_a_graph_stays_in_the_statement() {
    type_pair_before(
        lang!(trig, TrigDoc),
        TTL_ROLES,
        (TRIG_BEFORE, "    foaf:knows", "    foaf:age 42 ;\n"),
        ("foaf:age", &["Verb"], "Triples", "ex:Alice"),
    );
}

#[test]
fn sparql_pair_typed_in_a_group_stays_in_the_triple_pattern() {
    type_pair_before(
        lang!(sparql, QueryUnit),
        RQ_ROLES,
        (RQ_BEFORE, "    foaf:knows", "    ?age ?a ;\n"),
        ("?age", &["VerbSimple", "VerbPath"], "TriplesSameSubjectPath", "?alice"),
    );
}

/// A split the text makes stays free: a typed `.` after the `;`, then a new
/// subject for the next pair.  Deleting the `.` and the new name would cost
/// less than a split, but the user wrote them.  (The document is broken
/// further down, so the repair search runs.)
#[test]
fn a_split_the_text_makes_is_free() {
    let parse = lang!(trig, TrigDoc);
    let before = format!("{TRIG_BEFORE}ex:h {{ ex:x ex:y ex:z . }}\n");
    let after = "@prefix ex: <http://e/> .\n@prefix foaf: <http://f/> .\n\
                 ex:g {\n  ex:Alice a foaf:Person ; .\n  ex:Carol\n    foaf:knows ex:Bob .\n}\n\
                 ex:h { ex:x ex:y . }\n";
    let (_, _, prev) = parse(&before, None, SplitScope::Subtree);
    let (root, errors, _) = parse(after, Some(&prev), SplitScope::Subtree);
    assert!(errors > 0);
    assert_eq!(ancestor(&root, "ex:Carol", TTL_ROLES).as_deref(), Some("Subject"));
    assert!(enclosing(&root, "foaf:knows", "Triples").contains("ex:Carol"));

    let parse = lang!(sparql, QueryUnit);
    let before = RQ_BEFORE.replace("}\n", "}\nLIMIT 3\n");
    let after = "PREFIX foaf: <http://f/>\nSELECT * WHERE {\n  ?alice a foaf:Person ; .\n  ?carol\n    foaf:knows ?bob .\n}\nLIMIT\n";
    let (_, _, prev) = parse(&before, None, SplitScope::Subtree);
    let (root, errors, _) = parse(after, Some(&prev), SplitScope::Subtree);
    assert!(errors > 0);
    assert_eq!(ancestor(&root, "?carol", RQ_ROLES).as_deref(), Some("Subject1"));
    assert!(enclosing(&root, "foaf:knows", "TriplesSameSubjectPath").contains("?carol"));
}
