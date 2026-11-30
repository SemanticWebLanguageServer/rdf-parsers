# rdf-parsers

An error-tolerant RDF/SPARQL parser using an A\* search algorithm to find the lowest-cost parse of potentially malformed input.

## Architecture

Grammars are defined in BNF files (`grammars/turtle.txt`, `grammars/sparql.txt`) and compiled into Rust source by the `xtask` code generator. The generated files (`src/turtle.rs`, `src/sparql.rs`) are checked in — run `cargo xtask codegen` after changing a grammar to regenerate them. Each grammar produces a single `Rule { kind: SyntaxKind, state: usize }` struct. The A\* search explores parse states in best-first order, assigning error costs to mismatched tokens.

The output is a [rowan](https://github.com/rust-analyzer/rowan) concrete syntax tree that preserves all tokens including whitespace and errors.

## Conformance

The `conformance` crate runs the W3C conformance tests from two git submodules: [rdf-tests](https://github.com/w3c/rdf-tests) (Turtle, TriG, N-Triples, SPARQL) and [N3](https://github.com/w3c/N3) (N3). Fetch them with `git submodule update --init`, then run:

```
cargo test -p conformance --test turtle_conformance
cargo test -p conformance --test trig_conformance
cargo test -p conformance --test ntriples_conformance
cargo test -p conformance --test n3_conformance
cargo test -p conformance --test sparql_conformance
```

The N3 suite covers its Turtle tests (with the N3 verdict where N3 differs from Turtle), its parser tests and its extended parser tests. The reasoner tests are left out. Tests the N3 suite marks `rdft:Rejected` are generated with `#[ignore]` (run them with `-- --ignored`). N3 eval tests whose expected result holds formulas are checked for syntax only, since the converter does not represent formulas.

### Results

| Suite | Passing | Total | Ignored | % |
|---|---|---|---|---|
| Turtle (RDF 1.1) | 296 | 296 | | 100% |
| TriG (RDF 1.1) | 334 | 334 | | 100% |
| N-Triples (RDF 1.1) | 70 | 70 | | 100% |
| N3 | 1382 | 1382 | 123 | 100% |
| SPARQL 1.0 / 1.1 | 319 | 372 | | 86% |

### Why some tests fail

**SPARQL: semantic constraints the parser does not check.**
The W3C suite labels these as "negative syntax tests", but they need validation beyond the grammar:

- *Blank node reuse across graph boundaries*: reusing `_:x` in two separate graph patterns is forbidden by the SPARQL spec but accepted by the grammar.
- *Blank nodes in DELETE templates* (SPARQL Update): `DELETE { ?a :p [] }` is syntactically well-formed; the prohibition on anonymous blank nodes in DELETE is a semantic rule.
- *Nested aggregates / ungrouped variables*: `COUNT(COUNT(?x))` or projecting a variable not in the GROUP BY clause is a semantic error, not a grammar error.

## Known Limitations

### Fingerprint-based deduplication is approximate

The A\* search deduplicates parse states using a 128-bit fingerprint computed from the sequence of grammar rule *kinds* pushed onto the parse stack (`SyntaxKind` variant only), combined with the current token index and the top rule's internal state number.

This means two parse paths that arrive at the same top-of-stack (same rule kind + state, same token position) via different intermediate rule states deeper in the stack are treated as identical and merged. In an unambiguous grammar this is sound. For ambiguous grammars, valid parse paths can be silently discarded — only the highest-scoring path reaching any given state survives.
