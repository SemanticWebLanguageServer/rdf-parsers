# rdf-parsers

Error-tolerant parsers for RDF and SPARQL syntaxes. An A\* search repairs malformed input at a low cost, and the incremental parser uses the previous parse of the document to choose between repairs.

## Usage

Each syntax has a module (`turtle`, `trig`, `ntriples`, `n3`, `sparql`, `jsonld`) with its generated parser and a converter from the tree to the document model. An editor parses every version of a document with `parse_incremental_with`, and passes it the history that the previous call returned. Here the user adds a pair to a statement and has typed only its predicate, `foaf:age`:

```rust
use rdf_parsers::resolve::resolve;
use rdf_parsers::turtle::convert::convert;
use rdf_parsers::turtle::{Lang, Rule, SyntaxKind};
use rdf_parsers::{ParseOptions, parse_incremental_with};

let v1 = "@prefix ex: <http://example.org/> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
ex:alice a foaf:Person ;
    foaf:knows ex:bob .
";
let (parse, history) =
    parse_incremental_with(Rule::new(SyntaxKind::TurtleDoc), v1, None, ParseOptions::default());
assert_eq!(parse.errors.len(), 0);

// The user starts a new pair and has typed only its predicate.
let v2 = v1.replace("    foaf:knows", "    foaf:age\n    foaf:knows");
let (parse, _history) = parse_incremental_with(
    Rule::new(SyntaxKind::TurtleDoc),
    &v2,
    Some(&history),
    ParseOptions::default(),
);
assert!(parse.errors.len() > 0);

// The tree keeps every token, errors included, and still turns into RDF.
let tree = parse.syntax::<Lang>();
assert_eq!(tree.text().to_string(), v2);
let rdf = resolve(&convert(&tree), None);

// History keeps `foaf:knows ex:bob` a pair of `ex:alice`. Without it (`None`
// instead of `Some(&history)`), `foaf:knows` becomes an object of `foaf:age`.
let knows = "<http://example.org/alice> <http://xmlns.com/foaf/0.1/knows> <http://example.org/bob>";
assert!(rdf.quads.iter().any(|q| q.to_string().starts_with(knows)));
```

`parse_fast` parses a document known to be valid, without repairs. `ParseOptions` sets a time budget for the search and chooses its engine. To find a term's role, look at the rule node around it in the tree, such as `SyntaxKind::Subject`. The integration tests in `tests/` show more uses.

## Architecture

Each syntax has a grammar file in `grammars/` (Turtle, TriG, N-Triples, N3, SPARQL, JSON-LD), in the EBNF notation that W3C specifications use, with extra sections that name tokens and set construct costs, brackets and formatting hints. The `xtask` code generator compiles each grammar into `src/<syntax>/parser.rs`. The generated files are checked in: run `cargo codegen` (or `cargo codegen turtle` for one grammar) after changing a grammar. Each grammar produces a single `Rule { kind: SyntaxKind, state: usize }` struct.

The A\* search explores parse states in best-first order. A repair is priced per construct, not per token: inserting a token costs 1, deleting one costs 4, and a construct the repair invents adds the penalty from the grammar's `=== construct_cost ===` section. With a previous parse, giving a token another role than it had there, or splitting one of its statements, costs 50 (see `src/a_star.rs`). The default engine prunes the search to stay fast, so it finds a cheap parse, not always the cheapest one.

The output is a [rowan](https://github.com/rust-analyzer/rowan) concrete syntax tree that preserves all tokens including whitespace and errors.

## Conformance

The `conformance` crate runs the W3C conformance tests from two git submodules: [rdf-tests](https://github.com/w3c/rdf-tests) (Turtle, TriG, N-Triples, SPARQL) and [N3](https://github.com/w3c/N3) (N3). Fetch them with `git submodule update --init`, then run:

```sh
cargo test -p conformance --test turtle_conformance
cargo test -p conformance --test turtle12_conformance
cargo test -p conformance --test trig_conformance
cargo test -p conformance --test ntriples_conformance
cargo test -p conformance --test ntriples12_conformance
cargo test -p conformance --test n3_conformance
cargo test -p conformance --test sparql_conformance
cargo test -p conformance --test sparql12_conformance
```

The N3 suite covers its Turtle tests (with the N3 verdict where N3 differs from Turtle), its parser tests and its extended parser tests. The reasoner tests are left out. Tests the N3 suite marks `rdft:Rejected` are generated with `#[ignore]` (run them with `-- --ignored`). N3 eval tests whose expected result holds formulas are checked for syntax only, since the converter does not represent formulas.

The RDF 1.2 Turtle suite (a W3C Working Draft) runs its syntax tests and its evaluation tests. An evaluation test compares the document's triples, triple terms included, with the expected N-Triples, read by the N-Triples 1.2 parser; graphs compare as sets, blank node labels up to renaming. The Turtle grammar follows RDF 1.2; the RDF 1.1 Turtle suite runs against the same grammar.

The RDF 1.2 N-Triples suite (a W3C Working Draft) runs its syntax tests and its canonicalization tests. A canonicalization test writes the document's triples in canonical N-Triples and compares them with the expected text, blank node labels up to renaming (the resolver relabels them).

The SPARQL suites run the syntax tests. The SPARQL 1.2 suite (a W3C Working Draft) also parses the query or update of each of its evaluation tests, as a positive syntax test: those cover the new functions (`LANGDIR`, `TRIPLE`, `isTRIPLE`, ...), which its syntax tests leave out.

### Results

| Suite | Passing | Total | Ignored | % |
|---|---|---|---|---|
| Turtle (RDF 1.1) | 313 | 313 | | 100% |
| Turtle (RDF 1.2) | 109 | 109 | | 100% |
| TriG (RDF 1.1) | 356 | 356 | | 100% |
| N-Triples (RDF 1.1) | 70 | 70 | | 100% |
| N-Triples (RDF 1.2) | 75 | 75 | | 100% |
| N3 | 1382 | 1382 | 123 | 100% |
| SPARQL 1.0 / 1.1 | 325 | 371 | | 88% |
| SPARQL 1.2 | 239 | 256 | | 93% |

### Why some tests fail

**SPARQL: semantic constraints the parser does not check.**
The W3C suite labels these as "negative syntax tests", but they need validation beyond the grammar:

- *Blank node reuse across graph boundaries*: reusing `_:x` in two separate graph patterns is forbidden by the SPARQL spec but accepted by the grammar.
- *Blank nodes in DELETE templates* (SPARQL Update): `DELETE { ?a :p [] }` is syntactically well-formed; the prohibition on anonymous blank nodes in DELETE is a semantic rule. An annotation without a named reifier (`DELETE { ?s :p ?o {| :q 1 |} }`, or the same in `DELETE DATA`) introduces such a blank node too.
- *Nested aggregates / ungrouped variables*: `COUNT(COUNT(?x))` or projecting a variable not in the GROUP BY clause is a semantic error, not a grammar error. So are a variable listed twice in `VALUES`, a `VALUES` row with too many or too few values, and a `SELECT` expression that assigns a variable already in scope (`(COUNT(*) AS ?c)` when a trailing `VALUES` binds `?c`).
- *Annotations after property paths* (SPARQL 1.2): a reifier (`~ :r`) or an annotation block (`{| ... |}`) may only follow an object whose predicate is an IRI, `a` or a variable. The grammar allows one after any path (`?s :p/:q ?o {| ... |}`).

**SPARQL: `INSERT DATA`, `DELETE DATA` and `DELETE WHERE` across lines.**
Each is lexed as one token with a single space, so a line break or a comment between the two words is an error.

## Known Limitations

### SPARQL 1.0 / 1.1 codepoint escapes

SPARQL 1.0 and 1.1 replace `\u`/`\U` escapes anywhere in a query before parsing it (`\u0041SK {}` is `ASK {}`). The parser reads the text as written, so that the tree's ranges point into the editor's text, and reads escapes only in IRIs and strings, as SPARQL 1.2 and Turtle do. The SPARQL 1.1 suite has no test for the difference.

### Fingerprint-based deduplication is approximate

The A\* search deduplicates parse states using a 128-bit fingerprint computed from the sequence of grammar rule *kinds* pushed onto the parse stack (`SyntaxKind` variant only), combined with the current token index and the top rule's internal state number.

This means two parse paths that arrive at the same top-of-stack (same rule kind + state, same token position) via different intermediate rule states deeper in the stack are treated as identical and merged. In an unambiguous grammar this is sound. For ambiguous grammars, valid parse paths can be silently discarded — only the highest-scoring path reaching any given state survives.
