use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();

    // ── Turtle ────────────────────────────────────────────────────────────────
    let turtle_dir = format!("{}/rdf-tests/rdf/rdf11/rdf-turtle", manifest_dir);
    let turtle_manifest =
        fs::read_to_string(format!("{}/manifest.ttl", turtle_dir)).expect("turtle manifest");
    let turtle_tests = parse_rdf_manifest(
        &turtle_manifest,
        "Turtle",
        &turtle_dir,
        "https://w3c.github.io/rdf-tests/rdf/rdf11/rdf-turtle/",
    );
    fs::write(Path::new(&out_dir).join("turtle_tests.rs"), generate_tests(&turtle_tests, "turtle"))
        .unwrap();
    println!("cargo:rerun-if-changed={}/manifest.ttl", turtle_dir);

    // ── Turtle 1.2 ────────────────────────────────────────────────────────────
    // The syntax and evaluation tests of the RDF 1.2 suite.
    let mut all_turtle12: Vec<TestEntry> = Vec::new();
    for name in ["syntax", "eval"] {
        let dir = format!("{}/rdf-tests/rdf/rdf12/rdf-turtle/{}", manifest_dir, name);
        let manifest_path = format!("{}/manifest.ttl", dir);
        let content = fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
            panic!("cannot read {manifest_path}: run `git submodule update --init conformance/rdf-tests`")
        });
        let assumed_base = format!("https://w3c.github.io/rdf-tests/rdf/rdf12/rdf-turtle/{}/", name);
        all_turtle12.append(&mut parse_rdf_manifest(&content, "Turtle", &dir, &assumed_base));
        println!("cargo:rerun-if-changed={}", manifest_path);
    }
    fs::write(Path::new(&out_dir).join("turtle12_tests.rs"), generate_tests(&all_turtle12, "turtle12"))
        .unwrap();

    // ── TriG ─────────────────────────────────────────────────────────────────
    let trig_dir = format!("{}/rdf-tests/rdf/rdf11/rdf-trig", manifest_dir);
    let trig_manifest =
        fs::read_to_string(format!("{}/manifest.ttl", trig_dir)).expect("trig manifest");
    let trig_tests = parse_rdf_manifest(
        &trig_manifest,
        "Trig",
        &trig_dir,
        "https://w3c.github.io/rdf-tests/rdf/rdf11/rdf-trig/",
    );
    fs::write(Path::new(&out_dir).join("trig_tests.rs"), generate_tests(&trig_tests, "trig"))
        .unwrap();
    println!("cargo:rerun-if-changed={}/manifest.ttl", trig_dir);

    // ── N-Triples ─────────────────────────────────────────────────────────────
    let nt_dir = format!("{}/rdf-tests/rdf/rdf11/rdf-n-triples", manifest_dir);
    let nt_manifest =
        fs::read_to_string(format!("{}/manifest.ttl", nt_dir)).expect("n-triples manifest");
    let nt_tests = parse_rdf_manifest(
        &nt_manifest,
        "NTriples",
        &nt_dir,
        "https://w3c.github.io/rdf-tests/rdf/rdf11/rdf-n-triples/",
    );
    fs::write(Path::new(&out_dir).join("ntriples_tests.rs"), generate_tests(&nt_tests, "ntriples"))
        .unwrap();
    println!("cargo:rerun-if-changed={}/manifest.ttl", nt_dir);

    // ── N-Triples 1.2 ─────────────────────────────────────────────────────────
    // The syntax and canonicalization (C14N) tests of the RDF 1.2 suite.
    let mut all_nt12: Vec<TestEntry> = Vec::new();
    for name in ["syntax", "c14n"] {
        let dir = format!("{}/rdf-tests/rdf/rdf12/rdf-n-triples/{}", manifest_dir, name);
        let manifest_path = format!("{}/manifest.ttl", dir);
        let content = fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
            panic!("cannot read {manifest_path}: run `git submodule update --init conformance/rdf-tests`")
        });
        let assumed_base = format!("https://w3c.github.io/rdf-tests/rdf/rdf12/rdf-n-triples/{}/", name);
        all_nt12.append(&mut parse_rdf_manifest(&content, "NTriples", &dir, &assumed_base));
        println!("cargo:rerun-if-changed={}", manifest_path);
    }
    fs::write(Path::new(&out_dir).join("ntriples12_tests.rs"), generate_tests(&all_nt12, "ntriples"))
        .unwrap();

    // ── N3 (w3c/N3 repository, submodule conformance/N3) ──────────────────────
    // The suite's Turtle tests (with N3 types where N3 differs from Turtle),
    // the parser tests and the extended parser tests. The reasoner tests
    // test reasoning, not parsing, and are left out.
    let n3_base = format!("{}/N3/tests", manifest_dir);
    let n3_manifests: &[(&str, &str, &str)] = &[
        ("TurtleTests", "manifest.ttl", "turtle"),
        ("N3Tests", "manifest-parser.ttl", "parser"),
        ("N3Tests", "manifest-extended.ttl", "extended"),
    ];
    let mut all_n3: Vec<TestEntry> = Vec::new();
    for (rel_dir, file, key) in n3_manifests {
        let dir = format!("{}/{}", n3_base, rel_dir);
        let manifest_path = format!("{}/{}", dir, file);
        let content = fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
            panic!("cannot read {manifest_path}: run `git submodule update --init conformance/N3`")
        });
        let assumed_base = format!("https://w3c.github.io/N3/tests/{}/", rel_dir);
        all_n3.append(&mut parse_n3_manifest(&content, &dir, &assumed_base, key));
        println!("cargo:rerun-if-changed={}", manifest_path);
    }
    fs::write(Path::new(&out_dir).join("n3_tests.rs"), generate_tests(&all_n3, "n3")).unwrap();

    // ── SPARQL ────────────────────────────────────────────────────────────────
    let sparql_base = format!("{}/rdf-tests/sparql", manifest_dir);
    let sparql_dirs: &[(&str, &str)] = &[
        // sparql 1.0
        ("sparql10/syntax-sparql1", "https://www.w3.org/2001/sw/DataAccess/tests/data-r2/syntax-sparql1/"),
        ("sparql10/syntax-sparql2", "https://www.w3.org/2001/sw/DataAccess/tests/data-r2/syntax-sparql2/"),
        ("sparql10/syntax-sparql3", "https://www.w3.org/2001/sw/DataAccess/tests/data-r2/syntax-sparql3/"),
        ("sparql10/syntax-sparql4", "https://www.w3.org/2001/sw/DataAccess/tests/data-r2/syntax-sparql4/"),
        ("sparql10/syntax-sparql5", "https://www.w3.org/2001/sw/DataAccess/tests/data-r2/syntax-sparql5/"),
        // sparql 1.1
        ("sparql11/syntax-query",   "https://www.w3.org/2009/sparql/docs/tests/data-sparql11/syntax-query/"),
        ("sparql11/syntax-update-1","https://www.w3.org/2009/sparql/docs/tests/data-sparql11/syntax-update-1/"),
        ("sparql11/syntax-update-2","https://www.w3.org/2009/sparql/docs/tests/data-sparql11/syntax-update-2/"),
        ("sparql11/syntax-fed",     "https://www.w3.org/2009/sparql/docs/tests/data-sparql11/syntax-fed/"),
        ("sparql11/aggregates",     "https://www.w3.org/2009/sparql/docs/tests/data-sparql11/aggregates/"),
        ("sparql11/construct",      "https://www.w3.org/2009/sparql/docs/tests/data-sparql11/construct/"),
        ("sparql11/delete-insert",  "https://www.w3.org/2009/sparql/docs/tests/data-sparql11/delete-insert/"),
        ("sparql11/grouping",       "https://www.w3.org/2009/sparql/docs/tests/data-sparql11/grouping/"),
    ];

    let mut all_sparql: Vec<TestEntry> = Vec::new();
    for (rel_dir, assumed_base) in sparql_dirs {
        let dir = format!("{}/{}", sparql_base, rel_dir);
        let manifest_path = format!("{}/manifest.ttl", dir);
        // dir key: "sparql10_syntax_sparql3" etc. from "sparql10/syntax-sparql3"
        let dir_key = rel_dir.replace('/', "_").replace('-', "_");
        if let Ok(content) = fs::read_to_string(&manifest_path) {
            let mut tests = parse_sparql_manifest(&content, &dir, assumed_base, &dir_key, false);
            all_sparql.append(&mut tests);
            println!("cargo:rerun-if-changed={}", manifest_path);
        }
    }

    fs::write(
        Path::new(&out_dir).join("sparql_tests.rs"),
        generate_tests(&all_sparql, "sparql"),
    )
    .unwrap();

    // ── SPARQL 1.2 ────────────────────────────────────────────────────────────
    // Every directory of the 1.2 suite. Besides its syntax tests, the query
    // or update of each evaluation test must parse too: those cover the new
    // functions (LANGDIR, TRIPLE, isTRIPLE, ...) and `!!`, which the syntax
    // tests leave out.
    let sparql12_dirs = [
        "codepoint-escapes",
        "eval-triple-terms",
        "expression",
        "grouping",
        "lang-basedir",
        "rdf11",
        "syntax",
        "syntax-triple-terms-negative",
        "syntax-triple-terms-positive",
        "version",
    ];
    let mut all_sparql12: Vec<TestEntry> = Vec::new();
    for name in sparql12_dirs {
        let dir = format!("{}/sparql12/{}", sparql_base, name);
        let manifest_path = format!("{}/manifest.ttl", dir);
        let content = fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
            panic!("cannot read {manifest_path}: run `git submodule update --init conformance/rdf-tests`")
        });
        let assumed_base = format!("https://w3c.github.io/rdf-tests/sparql/sparql12/{}/", name);
        let dir_key = format!("sparql12_{}", name.replace('-', "_"));
        all_sparql12.append(&mut parse_sparql_manifest(&content, &dir, &assumed_base, &dir_key, true));
        println!("cargo:rerun-if-changed={}", manifest_path);
    }
    fs::write(
        Path::new(&out_dir).join("sparql12_tests.rs"),
        generate_tests(&all_sparql12, "sparql"),
    )
    .unwrap();
}

// ── shared types ──────────────────────────────────────────────────────────────

#[derive(Debug)]
enum TestType {
    PositiveSyntax,
    NegativeSyntax,
    NegativeEval,
    Eval,
    /// Parse the action, write it in canonical N-Triples, compare with the
    /// result as text.
    C14N,
}

struct TestEntry {
    name: String,
    test_type: TestType,
    action: String,
    result: Option<String>,
    base_iri: String,
    /// Why the test is generated with `#[ignore]`, if it is.
    ignore: Option<String>,
    /// A line of documentation for the generated test.
    note: Option<String>,
}

fn extract_angle_value(line: &str) -> Option<String> {
    let start = line.find('<')? + 1;
    let end = start + line[start..].find('>')?;
    Some(line[start..end].to_string())
}

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

// ── RDF (Turtle / TriG / N-Triples) manifest parser ──────────────────────────
//
// A test starts on a line with its type, `rdf:type rdft:TestTurtleEval ;`,
// after its subject on the same line or alone on the line before; and ends
// with a line `.`.  The subject is `<#name>` (RDF 1.1) or `trs:name` (RDF
// 1.2).

/// The local name of a test's subject: `<#name>`, `:name` or `trs:name`.
fn manifest_subject(token: &str) -> Option<String> {
    if let Some(rest) = token.strip_prefix("<#") {
        return rest.strip_suffix('>').map(str::to_string);
    }
    let (_, local) = token.split_once(':')?;
    (!local.is_empty()).then(|| local.to_string())
}

fn parse_rdf_manifest(
    content: &str,
    format: &str,
    base_dir: &str,
    assumed_base: &str,
) -> Vec<TestEntry> {
    let positive = format!("Test{}PositiveSyntax", format);
    let negative = format!("Test{}NegativeSyntax", format);
    let neg_eval = format!("Test{}NegativeEval", format);
    let eval = format!("Test{}Eval", format);
    let c14n = format!("Test{}PositiveC14N", format);

    let mut entries: Vec<TestEntry> = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_type: Option<TestType> = None;
    let mut cur_action: Option<String> = None;
    let mut cur_result: Option<String> = None;

    let flush = |name: Option<String>,
                 ty: Option<TestType>,
                 action: Option<String>,
                 result: Option<String>,
                 entries: &mut Vec<TestEntry>| {
        if let (Some(name), Some(ty), Some(action)) = (name, ty, action) {
            let file_name = Path::new(&action)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let base_iri = format!("{}{}", assumed_base, file_name);
            entries.push(TestEntry {
                name,
                test_type: ty,
                action,
                result,
                base_iri,
                ignore: None,
                note: None,
            });
        }
    };

    let mut last_subject: Option<String> = None;
    for line in content.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = t.split_whitespace().collect();

        if t.contains("rdf:type rdft:") {
            flush(cur_name.take(), cur_type.take(), cur_action.take(), cur_result.take(), &mut entries);
            let name = match words[0] {
                "rdf:type" => last_subject.take(),
                subject => manifest_subject(subject),
            };
            if let Some(name) = name {
                let test_type = if t.contains(&positive) {
                    Some(TestType::PositiveSyntax)
                } else if t.contains(&neg_eval) {
                    Some(TestType::NegativeEval)
                } else if t.contains(&negative) {
                    Some(TestType::NegativeSyntax)
                } else if t.contains(&eval) {
                    Some(TestType::Eval)
                } else if t.contains(&c14n) {
                    Some(TestType::C14N)
                } else {
                    None
                };
                if let Some(ty) = test_type {
                    cur_name = Some(name);
                    cur_type = Some(ty);
                }
            }
        } else if words.len() == 1 {
            last_subject = manifest_subject(words[0]);
        }

        if cur_name.is_some() {
            if t.starts_with("mf:action") {
                if let Some(file) = extract_angle_value(t) {
                    cur_action = Some(format!("{}/{}", base_dir, file));
                }
            } else if t.starts_with("mf:result") {
                if let Some(file) = extract_angle_value(t) {
                    cur_result = Some(format!("{}/{}", base_dir, file));
                }
            } else if t == "." {
                flush(cur_name.take(), cur_type.take(), cur_action.take(), cur_result.take(), &mut entries);
            }
        }
    }
    flush(cur_name, cur_type, cur_action, cur_result, &mut entries);
    entries
}

// ── SPARQL manifest parser ────────────────────────────────────────────────────
//
// SPARQL manifests use several format variations across sparql10/11/12:
//   ":name rdf:type mf:TestType ;"      (name + type on same line)
//   ":name a mf:TestType ;"             (a-shorthand on same line)
//   ":name\n    a mf:TestType ;"        (name alone, type on next line)
//   ":name mf:name "..." ;\n  rdf:type" (name + mf:name first, type later)
//
// Strategy: sliding-window scan — for each `mf:action` line, look back up to
// 15 lines to find the test type and local name.
//
// With `eval_queries`, the query (`qt:query <x.rq>`) or update
// (`ut:request <x.ru>`) of an evaluation test becomes a positive syntax test.

fn parse_sparql_manifest(
    content: &str,
    base_dir: &str,
    assumed_base: &str,
    dir_key: &str,
    eval_queries: bool,
) -> Vec<TestEntry> {
    let lines: Vec<&str> = content.lines().collect();

    let pos_markers = [
        "mf:PositiveSyntaxTest11",
        "mf:PositiveUpdateSyntaxTest11",
        "mf:PositiveSyntaxTest",
    ];
    let neg_markers = [
        "mf:NegativeSyntaxTest11",
        "mf:NegativeUpdateSyntaxTest11",
        "mf:NegativeSyntaxTest",
    ];

    let mut entries: Vec<TestEntry> = Vec::new();

    let eval_markers = ["mf:QueryEvaluationTest", "mf:UpdateEvaluationTest"];
    fn eval_query_at(t: &str) -> Option<&str> {
        ["qt:query", "ut:request"]
            .iter()
            .find_map(|key| t.find(key).map(|at| &t[at..]))
    }

    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        let eval_query = if eval_queries { eval_query_at(t) } else { None };
        if !t.starts_with("mf:action") && eval_query.is_none() {
            continue;
        }
        let file = match extract_angle_value(eval_query.unwrap_or(t)) {
            Some(f) => f,
            None => continue,
        };
        // Only consider .rq and .ru files (query/update)
        if !file.ends_with(".rq") && !file.ends_with(".ru") {
            continue;
        }

        let window_start = i.saturating_sub(15);
        let window = &lines[window_start..=i];

        let mut test_type: Option<TestType> = None;
        let mut test_name: Option<String> = None;

        for wline in window.iter() {
            let wt = wline.trim();

            if pos_markers.iter().any(|&m| wt.contains(m)) {
                test_type = Some(TestType::PositiveSyntax);
            } else if neg_markers.iter().any(|&m| wt.contains(m)) {
                test_type = Some(TestType::NegativeSyntax);
            } else if eval_markers.iter().any(|&m| wt.contains(m)) {
                // An evaluation test's query is valid; its `mf:action` is a
                // blank node, so only a `qt:query` / `ut:request` line counts.
                test_type = eval_query.is_some().then_some(TestType::PositiveSyntax);
            }

            // Local name: line starts with optional whitespace then ':identifier'
            // (not '://' which would be a URL, not a predicate like 'rdf:type')
            let stripped = wline.trim_start();
            if stripped.starts_with(':') && !stripped.starts_with("://") {
                let rest = &stripped[1..];
                let end = rest
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(rest.len());
                let candidate = &rest[..end];
                // Must look like an identifier (no slashes, not just punctuation)
                if !candidate.is_empty()
                    && !candidate.contains('/')
                    && candidate.chars().next().map(|c| c.is_alphanumeric() || c == '_' || c == '-').unwrap_or(false)
                {
                    test_name = Some(candidate.to_string());
                }
            }
        }

        let test_type = match test_type {
            Some(t) => t,
            None => continue,
        };
        // Build unique name: dir_key + local name (or filename)
        let local = test_name.unwrap_or_else(|| {
            file.trim_end_matches(".rq")
                .trim_end_matches(".ru")
                .to_string()
        });
        let name = format!("{}_{}", dir_key, local);

        let action = format!("{}/{}", base_dir, file);
        let base_iri = format!("{}{}", assumed_base, file);

        entries.push(TestEntry {
            name,
            test_type,
            action,
            result: None,
            base_iri,
            ignore: None,
            note: None,
        });
    }

    entries
}

// ── N3 manifest parser ────────────────────────────────────────────────────────
//
// The w3c/N3 manifests put the test's name and its type on one line
// (`:name a test:TestN3PositiveSyntax ;`) or the name on a line of its own
// with the type on the next, and end each test with a line ending in `.`.
// The suite's copy of the Turtle tests gives each test a Turtle type and,
// usually, an N3 type (`a rdft:TestTurtleNegativeSyntax,
// test:TestN3PositiveSyntax`): the N3 type decides.

fn parse_n3_manifest(
    content: &str,
    base_dir: &str,
    assumed_base: &str,
    dir_key: &str,
) -> Vec<TestEntry> {
    struct Cur {
        name: String,
        types: Vec<String>,
        action: Option<String>,
        result: Option<String>,
        rejected: bool,
    }

    fn finish(cur: Cur, base_dir: &str, assumed_base: &str, dir_key: &str) -> Option<TestEntry> {
        let action = cur.action?;
        let has = |t: &str| cur.types.iter().any(|x| x == t);
        let mut note = None;
        let (test_type, result) = if has("TestN3PositiveSyntax") {
            (TestType::PositiveSyntax, None)
        } else if has("TestN3NegativeSyntax") {
            (TestType::NegativeSyntax, None)
        } else if has("TestN3Eval") {
            match cur.result {
                Some(r) if r.ends_with(".nt") => (TestType::Eval, Some(r)),
                Some(r) => {
                    note = Some(format!(
                        "Eval test checked for syntax only: the expected result <{r}> \
                         holds formulas, which the N3 converter does not represent."
                    ));
                    (TestType::PositiveSyntax, None)
                }
                None => (TestType::PositiveSyntax, None),
            }
        } else if has("TestTurtlePositiveSyntax") {
            (TestType::PositiveSyntax, None)
        } else if has("TestTurtleNegativeSyntax") || has("TestTurtleNegativeEval") {
            (TestType::NegativeSyntax, None)
        } else if has("TestTurtleEval") {
            (TestType::Eval, cur.result)
        } else {
            return None;
        };
        let ignore = cur
            .rejected
            .then(|| "rejected (rdft:Rejected) by the N3 test suite".to_string());
        Some(TestEntry {
            name: format!("{}_{}", dir_key, cur.name),
            test_type,
            base_iri: format!("{}{}", assumed_base, action),
            action: format!("{}/{}", base_dir, action),
            result: result.map(|r| format!("{}/{}", base_dir, r)),
            ignore,
            note,
        })
    }

    /// The local name of a subject token: `:name` or `<#name>`.
    fn subject_name(token: &str) -> Option<String> {
        if let Some(rest) = token.strip_prefix("<#") {
            rest.strip_suffix('>').map(str::to_string)
        } else if token.starts_with(':') && token.len() > 1 {
            Some(token[1..].to_string())
        } else {
            None
        }
    }

    let mut entries = Vec::new();
    let mut cur: Option<Cur> = None;
    let mut last_subject: Option<String> = None;

    for line in content.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        // The words naming the test's types, after `a` or `rdf:type`.
        let type_at = words.iter().position(|w| *w == "a" || *w == "rdf:type");
        let types: Vec<String> = type_at
            .map(|i| {
                words[i + 1..]
                    .iter()
                    .map(|w| w.trim_end_matches([',', ';', '.']))
                    .filter_map(|w| w.split_once(":Test").map(|(_, ty)| format!("Test{ty}")))
                    .collect()
            })
            .unwrap_or_default();

        if !types.is_empty() {
            let name = match type_at {
                Some(0) => last_subject.take(),
                _ => subject_name(words[0]),
            };
            if let Some(c) = cur.take() {
                entries.extend(finish(c, base_dir, assumed_base, dir_key));
            }
            cur = name.map(|name| Cur {
                name,
                types,
                action: None,
                result: None,
                rejected: false,
            });
        } else if words.len() == 1 {
            last_subject = subject_name(words[0]);
        }

        if let Some(c) = cur.as_mut() {
            if let Some(i) = words.iter().position(|w| *w == "mf:action") {
                c.action = words.get(i + 1).and_then(|w| extract_angle_value(w));
            }
            if let Some(i) = words.iter().position(|w| *w == "mf:result") {
                c.result = words.get(i + 1).and_then(|w| extract_angle_value(w));
            }
            if let Some(i) = words.iter().position(|w| *w == "rdft:approval") {
                c.rejected = words
                    .get(i + 1)
                    .is_some_and(|w| w.trim_end_matches([';', '.']) == "rdft:Rejected");
            }
            if t.ends_with('.') {
                let c = cur.take().unwrap();
                entries.extend(finish(c, base_dir, assumed_base, dir_key));
            }
        }
    }
    if let Some(c) = cur {
        entries.extend(finish(c, base_dir, assumed_base, dir_key));
    }
    entries
}

// ── code generator ────────────────────────────────────────────────────────────

fn generate_tests(entries: &[TestEntry], format: &str) -> String {
    let mut out = String::new();
    let mut used = std::collections::HashSet::new();
    for e in entries {
        let suf = sanitize(&e.name).to_lowercase();
        let base_name = match e.test_type {
            TestType::PositiveSyntax => format!("{}_positive_{}", format, suf),
            TestType::NegativeSyntax => format!("{}_negative_{}", format, suf),
            TestType::NegativeEval => format!("{}_negative_{}", format, suf),
            TestType::Eval => format!("{}_eval_{}", format, suf),
            TestType::C14N => format!("{}_c14n_{}", format, suf),
        };
        // Names that differ only in case or punctuation (`D.n3`, `d-n3`).
        let mut fn_name = base_name.clone();
        let mut n = 1;
        while !used.insert(fn_name.clone()) {
            n += 1;
            fn_name = format!("{}_{}", base_name, n);
        }

        let body = match &e.test_type {
            TestType::PositiveSyntax => {
                format!("    conformance::run_{}_positive_syntax({:?});", format, e.action)
            }
            TestType::NegativeSyntax | TestType::NegativeEval => {
                format!("    conformance::run_{}_negative_syntax({:?});", format, e.action)
            }
            TestType::Eval => match &e.result {
                Some(result) => format!(
                    "    conformance::run_{}_eval({:?}, {:?}, {:?});",
                    format, e.action, result, e.base_iri
                ),
                None => format!(
                    "    conformance::run_{}_positive_syntax({:?});",
                    format, e.action
                ),
            },
            TestType::C14N => match &e.result {
                Some(result) => format!(
                    "    conformance::run_{}_c14n({:?}, {:?});",
                    format, e.action, result
                ),
                None => format!(
                    "    conformance::run_{}_positive_syntax({:?});",
                    format, e.action
                ),
            },
        };

        if let Some(note) = &e.note {
            out.push_str(&format!("/// {}\n", note));
        }
        out.push_str("#[test]\n");
        if let Some(reason) = &e.ignore {
            out.push_str(&format!("#[ignore = {:?}]\n", reason));
        }
        out.push_str(&format!("fn {}() {{\n{}\n}}\n\n", fn_name, body));
    }
    out
}
