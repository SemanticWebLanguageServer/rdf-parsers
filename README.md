# rdf-parsers

An error-tolerant RDF/SPARQL parser using an A\* search algorithm to find the lowest-cost parse of potentially malformed input.

## Architecture

Grammars are defined in BNF files (`grammars/turtle.txt`, `grammars/sparql.txt`) and compiled into Rust source by the `xtask` code generator. The generated files (`src/turtle.rs`, `src/sparql.rs`) are checked in — run `cargo xtask codegen` after changing a grammar to regenerate them. Each grammar produces a single `Rule { kind: SyntaxKind, state: usize }` struct. The A\* search explores parse states in best-first order, assigning error costs to mismatched tokens.

The output is a [rowan](https://github.com/rust-analyzer/rowan) concrete syntax tree that preserves all tokens including whitespace and errors.

## Conformance

The `conformance` crate runs the W3C conformance tests from two git submodules: [rdf-tests](https://github.com/w3c/rdf-tests) (Turtle, TriG, N-Triples, SPARQL) and [N3](https://github.com/w3c/N3) (N3). Fetch them with `git submodule update --init`, then run:

```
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
