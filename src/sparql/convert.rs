use rowan::SyntaxNode;

use crate::Spanned;

use super::parser::{Lang, SyntaxKind};
use crate::model::*;

type Node = SyntaxNode<Lang>;

fn text_range(node: &Node) -> std::ops::Range<usize> {
    let r = node.text_range();
    r.start().into()..r.end().into()
}

fn child(node: &Node, kind: SyntaxKind) -> Option<Node> {
    node.children().find(|c| c.kind() == kind)
}

fn children(node: &Node, kind: SyntaxKind) -> impl Iterator<Item = Node> {
    node.children().filter(move |c| c.kind() == kind)
}

fn terminal_text(node: &Node) -> String {
    node.text().to_string()
}

/// Recursively find all descendants of a given kind.
fn collect_descendants(node: &Node, kind: SyntaxKind, out: &mut Vec<Node>) {
    for c in node.children() {
        if c.kind() == kind {
            out.push(c.clone());
        }
        collect_descendants(&c, kind, out);
    }
}

pub fn convert(root: &Node) -> Turtle {
    let mut base = None;
    let mut prefixes = Vec::new();
    let mut triples = Vec::new();

    let mut versions = Vec::new();

    // Extract base, prefix and version declarations from any Prologue in the tree.
    let mut prologues = Vec::new();
    collect_descendants(root, SyntaxKind::Prologue, &mut prologues);
    for prologue in &prologues {
        for bd in children(prologue, SyntaxKind::BaseDecl) {
            base = Some(Spanned(convert_base_decl(&bd), text_range(&bd)));
        }
        for pd in children(prologue, SyntaxKind::PrefixDecl) {
            prefixes.push(Spanned(convert_prefix_decl(&pd), text_range(&pd)));
        }
        for vd in children(prologue, SyntaxKind::VersionDecl) {
            versions.push(Spanned(convert_version_decl(&vd), text_range(&vd)));
        }
    }

    // Collect all triple patterns from the entire tree.
    collect_triples(root, &mut triples);

    let mut doc = Turtle::new(base, prefixes, triples);
    doc.versions = versions;
    doc
}

fn collect_triples(node: &Node, triples: &mut Vec<Spanned<Triple>>) {
    for child_node in node.children() {
        let kind = child_node.kind();
        match kind {
            SyntaxKind::TriplesSameSubject => {
                let range = text_range(&child_node);
                triples.push(Spanned(convert_triples_same_subject(&child_node), range));
            }
            SyntaxKind::TriplesSameSubjectPath => {
                let range = text_range(&child_node);
                triples.push(Spanned(
                    convert_triples_same_subject_path(&child_node),
                    range,
                ));
            }
            _ => {
                collect_triples(&child_node, triples);
            }
        }
    }
}

// ── prologue ─────────────────────────────────────────────────────────────────

fn convert_base_decl(node: &Node) -> Base {
    // BaseDecl ::= 'BASE' IRIREF
    let range = text_range(node);
    let nn = child(node, SyntaxKind::Iriref)
        .map(|n| iri_from_iriref_node(&n))
        .unwrap_or(NamedNode::Invalid);
    let nn_range = child(node, SyntaxKind::Iriref)
        .map(|n| text_range(&n))
        .unwrap_or(range.clone());
    Base(range, Spanned(nn, nn_range))
}

fn convert_prefix_decl(node: &Node) -> TurtlePrefix {
    // PrefixDecl ::= 'PREFIX' PNAME_NS IRIREF
    let range = text_range(node);
    let prefix_text = child(node, SyntaxKind::PnameNs)
        .map(|n| {
            let text = terminal_text(&n);
            let tr = text_range(&n);
            Spanned(text.trim_end_matches(':').to_string(), tr)
        })
        .unwrap_or_else(|| Spanned(String::new(), range.clone()));

    let value = child(node, SyntaxKind::Iriref)
        .map(|n| {
            let tr = text_range(&n);
            Spanned(iri_from_iriref_node(&n), tr)
        })
        .unwrap_or_else(|| Spanned(NamedNode::Invalid, range.clone()));

    TurtlePrefix {
        span: range,
        prefix: prefix_text,
        value,
    }
}

fn convert_version_decl(node: &Node) -> String {
    // VersionDecl ::= 'VERSION' VersionSpecifier
    // VersionSpecifier ::= STRING_LITERAL1 | STRING_LITERAL2
    child(node, SyntaxKind::VersionSpecifier)
        .and_then(|spec| spec.children().next())
        .map(|s| strip_string_delimiters(&terminal_text(&s)).0.to_string())
        .unwrap_or_default()
}

// ── TriplesSameSubject (CONSTRUCT, TriplesTemplate) ──────────────────────────

fn convert_triples_same_subject(node: &Node) -> Triple {
    // TriplesSameSubject ::= VarOrTerm PropertyListNotEmpty | TriplesNode PropertyList
    //                      | ReifiedTripleBlock
    // ReifiedTripleBlock ::= ReifiedTriple PropertyList
    let (subject, po_node) = if let Some(block) = child(node, SyntaxKind::ReifiedTripleBlock) {
        (
            reified_triple_subject(&block),
            child(&block, SyntaxKind::PropertyList)
                .and_then(|pl| child(&pl, SyntaxKind::PropertyListNotEmpty)),
        )
    } else if let Some(vot) = child(node, SyntaxKind::VarOrTerm) {
        let range = text_range(&vot);
        (
            Spanned(convert_var_or_term(&vot), range),
            child(node, SyntaxKind::PropertyListNotEmpty),
        )
    } else if let Some(tn) = child(node, SyntaxKind::TriplesNode) {
        let range = text_range(&tn);
        (
            Spanned(convert_triples_node(&tn), range),
            child(node, SyntaxKind::PropertyList)
                .and_then(|pl| child(&pl, SyntaxKind::PropertyListNotEmpty)),
        )
    } else {
        (Spanned(Term::Invalid, text_range(node)), None)
    };

    let po = po_node
        .map(|n| convert_property_list_not_empty(&n))
        .unwrap_or_default();

    Triple {
        subject,
        po,
        graph: None,
    }
}

// ── TriplesSameSubjectPath (WHERE clause TriplesBlock) ───────────────────────

fn convert_triples_same_subject_path(node: &Node) -> Triple {
    // TriplesSameSubjectPath ::= Subject1 PropertyListPathNotEmpty | Subject2 PropertyListPath
    //                          | ReifiedTripleBlockPath
    // Subject1 ::= VarOrTerm
    // Subject2 ::= TriplesNodePath
    // ReifiedTripleBlockPath ::= ReifiedTriple PropertyListPath
    let (subject, po_node) = if let Some(block) = child(node, SyntaxKind::ReifiedTripleBlockPath) {
        (
            reified_triple_subject(&block),
            child(&block, SyntaxKind::PropertyListPath)
                .and_then(|pl| child(&pl, SyntaxKind::PropertyListPathNotEmpty)),
        )
    } else if let Some(s1) = child(node, SyntaxKind::Subject1) {
        let range = text_range(&s1);
        let term = child(&s1, SyntaxKind::VarOrTerm)
            .map(|v| convert_var_or_term(&v))
            .unwrap_or(Term::Invalid);
        (
            Spanned(term, range),
            child(node, SyntaxKind::PropertyListPathNotEmpty),
        )
    } else if let Some(s2) = child(node, SyntaxKind::Subject2) {
        let range = text_range(&s2);
        let term = child(&s2, SyntaxKind::TriplesNodePath)
            .map(|t| convert_triples_node_path(&t))
            .unwrap_or(Term::Invalid);
        (
            Spanned(term, range),
            child(node, SyntaxKind::PropertyListPath)
                .and_then(|pl| child(&pl, SyntaxKind::PropertyListPathNotEmpty)),
        )
    } else {
        (Spanned(Term::Invalid, text_range(node)), None)
    };

    let po = po_node
        .map(|n| convert_property_list_path_not_empty(&n))
        .unwrap_or_default();

    Triple {
        subject,
        po,
        graph: None,
    }
}

// ── property lists ───────────────────────────────────────────────────────────

fn convert_property_list_not_empty(node: &Node) -> Vec<Spanned<PO>> {
    // PropertyListNotEmpty ::= Verb ObjectList (';' (Verb ObjectList)?)*
    let verbs: Vec<_> = children(node, SyntaxKind::Verb).collect();
    let object_lists: Vec<_> = children(node, SyntaxKind::ObjectList).collect();

    verbs
        .into_iter()
        .zip(object_lists.into_iter())
        .map(|(v, ol)| {
            let pred_range = text_range(&v);
            let predicate = Spanned(convert_verb(&v), pred_range);
            po(predicate, &ol, convert_object_list(&ol))
        })
        .collect()
}

/// A predicate with its objects, each with its RDF 1.2 annotations.  The
/// span runs from the predicate to the end of the object list.
fn po(
    predicate: Spanned<Term>,
    object_list: &Node,
    objects: Vec<(Spanned<Term>, Vec<Spanned<Annotation>>)>,
) -> Spanned<PO> {
    let range = predicate.span().start..text_range(object_list).end;
    let (object, annotations): (Vec<_>, Vec<_>) = objects.into_iter().unzip();
    let annotations = if annotations.iter().all(Vec::is_empty) {
        Vec::new()
    } else {
        annotations
    };
    Spanned(
        PO {
            predicate,
            object,
            annotations,
        },
        range,
    )
}

fn convert_property_list_path_not_empty(node: &Node) -> Vec<Spanned<PO>> {
    // PropertyListPathNotEmpty ::=
    //   (VerbPath | VerbSimple) ObjectListPath
    //   (';' ((VerbPath | VerbSimple) ObjectListPath)?)*
    //
    // Walk children in order, pairing verbs with their object lists.
    let mut result = Vec::new();
    let mut current_verb: Option<(Term, std::ops::Range<usize>)> = None;

    for child_node in node.children() {
        let kind = child_node.kind();
        match kind {
            SyntaxKind::VerbPath => {
                current_verb = Some((convert_verb_path(&child_node), text_range(&child_node)));
            }
            SyntaxKind::VerbSimple => {
                current_verb = Some((convert_verb_simple(&child_node), text_range(&child_node)));
            }
            SyntaxKind::ObjectListPath => {
                if let Some((pred, pred_range)) = current_verb.take() {
                    let objects = convert_object_list_path(&child_node);
                    result.push(po(Spanned(pred, pred_range), &child_node, objects));
                }
            }
            _ => {}
        }
    }

    result
}

// ── verbs ────────────────────────────────────────────────────────────────────

fn convert_verb(node: &Node) -> Term {
    // Verb ::= VarOrIri | 'a'
    if let Some(voi) = child(node, SyntaxKind::VarOrIri) {
        convert_var_or_iri(&voi)
    } else if let Some(alit) = child(node, SyntaxKind::Alit) {
        Term::NamedNode(NamedNode::A(alit.text_range().start().into()))
    } else {
        Term::Invalid
    }
}

fn convert_verb_path(node: &Node) -> Term {
    // VerbPath ::= Path
    // Walk: Path → PathAlternative → PathSequence → PathEltOrInverse → PathElt → PathPrimary
    child(node, SyntaxKind::Path)
        .and_then(|p| child(&p, SyntaxKind::PathAlternative))
        .and_then(|pa| child(&pa, SyntaxKind::PathSequence))
        .and_then(|ps| child(&ps, SyntaxKind::PathEltOrInverse))
        .and_then(|peoi| child(&peoi, SyntaxKind::PathElt))
        .and_then(|pe| child(&pe, SyntaxKind::PathPrimary))
        .map(|pp| convert_path_primary(&pp))
        .unwrap_or(Term::Invalid)
}

fn convert_path_primary(node: &Node) -> Term {
    // PathPrimary ::= iri | 'a' | '!' PathNegatedPropertySet | '(' Path ')'
    if let Some(iri) = child(node, SyntaxKind::Iri) {
        Term::NamedNode(convert_iri(&iri))
    } else if let Some(alit) = child(node, SyntaxKind::Alit) {
        Term::NamedNode(NamedNode::A(alit.text_range().start().into()))
    } else {
        Term::Invalid
    }
}

fn convert_verb_simple(node: &Node) -> Term {
    // VerbSimple ::= Var
    child(node, SyntaxKind::Var)
        .map(|v| convert_var(&v))
        .unwrap_or(Term::Invalid)
}

// ── object lists ─────────────────────────────────────────────────────────────

fn convert_object_list(node: &Node) -> Vec<(Spanned<Term>, Vec<Spanned<Annotation>>)> {
    // ObjectList ::= Object (',' Object)*
    // Object ::= GraphNode Annotation?
    children(node, SyntaxKind::Object)
        .map(|o| annotated_object(&o, SyntaxKind::GraphNode, convert_graph_node))
        .collect()
}

fn convert_object_list_path(node: &Node) -> Vec<(Spanned<Term>, Vec<Spanned<Annotation>>)> {
    // ObjectListPath ::= ObjectPath (',' ObjectPath)*
    // ObjectPath ::= GraphNodePath AnnotationPath?
    children(node, SyntaxKind::ObjectPath)
        .map(|op| annotated_object(&op, SyntaxKind::GraphNodePath, convert_graph_node_path))
        .collect()
}

/// An `Object` or `ObjectPath`: the term, spanned over its graph node (not
/// the annotations after it), and its annotations.
fn annotated_object(
    node: &Node,
    graph_node: SyntaxKind,
    convert: fn(&Node) -> Term,
) -> (Spanned<Term>, Vec<Spanned<Annotation>>) {
    let term = match child(node, graph_node) {
        Some(gn) => Spanned(convert(&gn), text_range(&gn)),
        None => Spanned(Term::Invalid, text_range(node)),
    };
    let annotations = node
        .children()
        .find(|c| {
            matches!(
                c.kind(),
                SyntaxKind::Annotation | SyntaxKind::AnnotationPath
            )
        })
        .map(|a| convert_annotations(&a))
        .unwrap_or_default();
    (term, annotations)
}

// ── graph nodes ──────────────────────────────────────────────────────────────

fn convert_graph_node(node: &Node) -> Term {
    // GraphNode ::= VarOrTerm | TriplesNode | ReifiedTriple
    if let Some(vot) = child(node, SyntaxKind::VarOrTerm) {
        convert_var_or_term(&vot)
    } else if let Some(tn) = child(node, SyntaxKind::TriplesNode) {
        convert_triples_node(&tn)
    } else if let Some(rt) = child(node, SyntaxKind::ReifiedTriple) {
        convert_reified_triple(&rt)
    } else {
        Term::Invalid
    }
}

fn convert_graph_node_path(node: &Node) -> Term {
    // GraphNodePath ::= VarOrTerm | TriplesNodePath | ReifiedTriple
    if let Some(vot) = child(node, SyntaxKind::VarOrTerm) {
        convert_var_or_term(&vot)
    } else if let Some(tnp) = child(node, SyntaxKind::TriplesNodePath) {
        convert_triples_node_path(&tnp)
    } else if let Some(rt) = child(node, SyntaxKind::ReifiedTriple) {
        convert_reified_triple(&rt)
    } else {
        Term::Invalid
    }
}

// ── RDF 1.2: reified triples, triple terms, annotations ──────────────────────

/// The subject of a `ReifiedTripleBlock` or `ReifiedTripleBlockPath`: its
/// reified triple.
fn reified_triple_subject(block: &Node) -> Spanned<Term> {
    match child(block, SyntaxKind::ReifiedTriple) {
        Some(rt) => Spanned(convert_reified_triple(&rt), text_range(&rt)),
        None => Spanned(Term::Invalid, text_range(block)),
    }
}

fn convert_reified_triple(node: &Node) -> Term {
    // ReifiedTriple ::= '<<' ReifiedTripleSubject Verb ReifiedTripleObject Reifier? '>>'
    let triple = convert_triple_parts(
        node,
        SyntaxKind::ReifiedTripleSubject,
        SyntaxKind::ReifiedTripleObject,
    );
    let reifier =
        child(node, SyntaxKind::Reifier).map(|r| Spanned(convert_reifier(&r), text_range(&r)));
    Term::Reified(Box::new(ReifiedTriple { triple, reifier }))
}

fn convert_triple_term(node: &Node) -> Term {
    // TripleTerm ::= '<<(' TripleTermSubject Verb TripleTermObject ')>>'
    Term::TripleTerm(Box::new(convert_triple_parts(
        node,
        SyntaxKind::TripleTermSubject,
        SyntaxKind::TripleTermObject,
    )))
}

/// Subject, `Verb` and object of a reified triple or triple term.  The
/// subject and object nodes each wrap one term (`Var`, `iri`, a literal,
/// `BlankNode`, `ReifiedTriple` or `TripleTerm`).
fn convert_triple_parts(node: &Node, subject: SyntaxKind, object: SyntaxKind) -> TripleTerm {
    let invalid = || Spanned(Term::Invalid, text_range(node));
    let part = |kind| {
        child(node, kind)
            .map(|n| Spanned(convert_single_term(&n), text_range(&n)))
            .unwrap_or_else(invalid)
    };
    let predicate = child(node, SyntaxKind::Verb)
        .map(|v| Spanned(convert_verb(&v), text_range(&v)))
        .unwrap_or_else(invalid);
    TripleTerm {
        subject: part(subject),
        predicate,
        object: part(object),
    }
}

/// The term a node such as `GraphTerm`, `ReifiedTripleSubject` or
/// `VarOrReifierId` wraps.
fn convert_single_term(node: &Node) -> Term {
    node.children()
        .find_map(|inner| {
            Some(match inner.kind() {
                SyntaxKind::Var => convert_var(&inner),
                SyntaxKind::Iri => Term::NamedNode(convert_iri(&inner)),
                SyntaxKind::Rdfliteral => Term::Literal(Literal::RDF(convert_rdf_literal(&inner))),
                SyntaxKind::NumericLiteral => Term::Literal(convert_numeric_literal(&inner)),
                SyntaxKind::BooleanLiteral => Term::Literal(convert_boolean_literal(&inner)),
                SyntaxKind::BlankNode => Term::BlankNode(convert_blank_node(&inner)),
                SyntaxKind::ReifiedTriple => convert_reified_triple(&inner),
                SyntaxKind::TripleTerm => convert_triple_term(&inner),
                _ => return None,
            })
        })
        .unwrap_or(Term::Invalid)
}

fn convert_reifier(node: &Node) -> Reifier {
    // Reifier ::= '~' VarOrReifierId?
    // VarOrReifierId ::= Var | iri | BlankNode
    let id = child(node, SyntaxKind::VarOrReifierId)
        .map(|v| Spanned(convert_single_term(&v), text_range(&v)));
    Reifier { id }
}

fn convert_annotations(node: &Node) -> Vec<Spanned<Annotation>> {
    // Annotation ::= (Reifier | AnnotationBlock)+
    // AnnotationPath ::= (Reifier | AnnotationBlockPath)+
    // AnnotationBlock ::= '{|' PropertyListNotEmpty '|}'
    // AnnotationBlockPath ::= '{|' PropertyListPathNotEmpty '|}'
    node.children()
        .filter_map(|c| {
            let annotation = match c.kind() {
                SyntaxKind::Reifier => Annotation::Reifier(convert_reifier(&c)),
                SyntaxKind::AnnotationBlock => Annotation::Block(
                    child(&c, SyntaxKind::PropertyListNotEmpty)
                        .map(|n| convert_property_list_not_empty(&n))
                        .unwrap_or_default(),
                ),
                SyntaxKind::AnnotationBlockPath => Annotation::Block(
                    child(&c, SyntaxKind::PropertyListPathNotEmpty)
                        .map(|n| convert_property_list_path_not_empty(&n))
                        .unwrap_or_default(),
                ),
                _ => return None,
            };
            Some(Spanned(annotation, text_range(&c)))
        })
        .collect()
}

// ── terms ────────────────────────────────────────────────────────────────────

fn convert_var_or_term(node: &Node) -> Term {
    // VarOrTerm ::= Var | GraphTerm
    if let Some(var) = child(node, SyntaxKind::Var) {
        convert_var(&var)
    } else if let Some(gt) = child(node, SyntaxKind::GraphTerm) {
        convert_graph_term(&gt)
    } else {
        Term::Invalid
    }
}

fn convert_var_or_iri(node: &Node) -> Term {
    // VarOrIri ::= Var | iri
    if let Some(var) = child(node, SyntaxKind::Var) {
        convert_var(&var)
    } else if let Some(iri) = child(node, SyntaxKind::Iri) {
        Term::NamedNode(convert_iri(&iri))
    } else {
        Term::Invalid
    }
}

fn convert_var(node: &Node) -> Term {
    // Var ::= VAR1 | VAR2
    let text = child(node, SyntaxKind::Var1)
        .or_else(|| child(node, SyntaxKind::Var2))
        .map(|n| terminal_text(&n));

    if let Some(text) = text {
        let offset: usize = node.text_range().start().into();
        let name = text
            .strip_prefix('?')
            .or_else(|| text.strip_prefix('$'))
            .unwrap_or(&text);
        Term::Variable(Variable(name.to_string(), offset))
    } else {
        Term::Invalid
    }
}

fn convert_graph_term(node: &Node) -> Term {
    // GraphTerm ::= iri | RDFLiteral | NumericLiteral | BooleanLiteral | BlankNode | NIL
    //             | TripleTerm
    if child(node, SyntaxKind::Nil).is_some() {
        Term::Collection(Vec::new())
    } else {
        convert_single_term(node)
    }
}

fn convert_boolean_literal(node: &Node) -> Literal {
    // BooleanLiteral ::= 'true' | 'false', case-insensitive like every keyword
    Literal::Boolean(node.text().to_string().trim().eq_ignore_ascii_case("true"))
}

// ── compound nodes ───────────────────────────────────────────────────────────

fn convert_triples_node(node: &Node) -> Term {
    // TriplesNode ::= Collection | BlankNodePropertyList
    if let Some(coll) = child(node, SyntaxKind::Collection) {
        Term::Collection(convert_collection(&coll))
    } else if let Some(bpl) = child(node, SyntaxKind::BlankNodePropertyList) {
        convert_blank_node_property_list(&bpl)
    } else {
        Term::Invalid
    }
}

fn convert_triples_node_path(node: &Node) -> Term {
    // TriplesNodePath ::= CollectionPath | BlankNodePropertyListPath
    if let Some(coll) = child(node, SyntaxKind::CollectionPath) {
        Term::Collection(convert_collection_path(&coll))
    } else if let Some(bplp) = child(node, SyntaxKind::BlankNodePropertyListPath) {
        convert_blank_node_property_list_path(&bplp)
    } else {
        Term::Invalid
    }
}

fn convert_collection(node: &Node) -> Vec<Spanned<Term>> {
    // Collection ::= '(' GraphNode+ ')'
    children(node, SyntaxKind::GraphNode)
        .map(|gn| {
            let range = text_range(&gn);
            Spanned(convert_graph_node(&gn), range)
        })
        .collect()
}

fn convert_collection_path(node: &Node) -> Vec<Spanned<Term>> {
    // CollectionPath ::= '(' GraphNodePath+ ')'
    children(node, SyntaxKind::GraphNodePath)
        .map(|gnp| {
            let range = text_range(&gnp);
            Spanned(convert_graph_node_path(&gnp), range)
        })
        .collect()
}

fn convert_blank_node_property_list(node: &Node) -> Term {
    // BlankNodePropertyList ::= '[' PropertyListNotEmpty ']'
    let offset: usize = node.text_range().start().into();
    let end: usize = node.text_range().end().into();
    let po = child(node, SyntaxKind::PropertyListNotEmpty)
        .map(|n| convert_property_list_not_empty(&n))
        .unwrap_or_default();
    Term::BlankNode(BlankNode::Unnamed(po, offset, end))
}

fn convert_blank_node_property_list_path(node: &Node) -> Term {
    // BlankNodePropertyListPath ::= '[' PropertyListPathNotEmpty ']'
    let offset: usize = node.text_range().start().into();
    let end: usize = node.text_range().end().into();
    let po = child(node, SyntaxKind::PropertyListPathNotEmpty)
        .map(|n| convert_property_list_path_not_empty(&n))
        .unwrap_or_default();
    Term::BlankNode(BlankNode::Unnamed(po, offset, end))
}

// ── atomic terms ─────────────────────────────────────────────────────────────

fn convert_iri(node: &Node) -> NamedNode {
    if let Some(iriref_node) = child(node, SyntaxKind::Iriref) {
        iri_from_iriref_node(&iriref_node)
    } else if let Some(pn) = child(node, SyntaxKind::PrefixedName) {
        convert_prefixed_name(&pn)
    } else {
        NamedNode::Invalid
    }
}

fn iri_from_iriref_node(node: &Node) -> NamedNode {
    let text = terminal_text(node);
    let offset: usize = node.text_range().start().into();
    let inner = text.trim_start_matches('<').trim_end_matches('>');
    NamedNode::Full(inner.to_string(), offset)
}

fn convert_prefixed_name(node: &Node) -> NamedNode {
    if let Some(pname_ln) = child(node, SyntaxKind::PnameLn) {
        let text = terminal_text(&pname_ln);
        let offset: usize = pname_ln.text_range().start().into();
        let (prefix, value) = text.split_once(':').unwrap_or((&text, ""));
        NamedNode::Prefixed {
            prefix: prefix.to_string(),
            value: value.to_string(),
            idx: offset,
            computed: None,
        }
    } else if let Some(pname_ns) = child(node, SyntaxKind::PnameNs) {
        let text = terminal_text(&pname_ns);
        let offset: usize = pname_ns.text_range().start().into();
        let prefix = text.trim_end_matches(':');
        NamedNode::Prefixed {
            prefix: prefix.to_string(),
            value: String::new(),
            idx: offset,
            computed: None,
        }
    } else {
        NamedNode::Invalid
    }
}

fn convert_blank_node(node: &Node) -> BlankNode {
    if let Some(label) = child(node, SyntaxKind::BlankNodeLabel) {
        let text = terminal_text(&label);
        let offset: usize = label.text_range().start().into();
        let name = text.strip_prefix("_:").unwrap_or(&text);
        BlankNode::Named(name.to_string(), offset)
    } else {
        let offset: usize = node.text_range().start().into();
        BlankNode::Unnamed(Vec::new(), offset, offset)
    }
}

fn convert_numeric_literal(node: &Node) -> Literal {
    // NumericLiteral ::= NumericLiteralUnsigned | NumericLiteralPositive | NumericLiteralNegative
    Literal::Numeric(node.text().to_string().trim().to_string())
}

fn convert_rdf_literal(node: &Node) -> RDFLiteral {
    // RDFLiteral ::= String (LANGTAG | '^^' iri)?
    // LANGTAG (`LANG_DIR` in SPARQL 1.2) ::= '@' [a-zA-Z]+ ('-' [a-zA-Z0-9]+)* ('--' [a-zA-Z]+)?
    let offset: usize = node.text_range().start().into();

    let (value, quote_style, len) = if let Some(str_node) = child(node, SyntaxKind::MyString) {
        let string_node = str_node.children().next();
        if let Some(sn) = string_node {
            let text = terminal_text(&sn);
            let (inner, style) = strip_string_delimiters(&text);
            (inner.to_string(), style, 1)
        } else {
            (String::new(), StringStyle::Double, 0)
        }
    } else {
        (String::new(), StringStyle::Double, 0)
    };

    let (lang, direction) = match child(node, SyntaxKind::Langtag) {
        Some(n) => {
            let text = terminal_text(&n);
            let (lang, direction) = split_lang_dir(text.strip_prefix('@').unwrap_or(&text));
            (Some(Spanned(lang.to_string(), text_range(&n))), direction)
        }
        None => (None, None),
    };

    let ty = child(node, SyntaxKind::Iri).map(|n| Spanned(convert_iri(&n), text_range(&n)));

    RDFLiteral {
        direction,
        value,
        quote_style,
        lang,
        ty,
        idx: offset,
        len,
    }
}

/// Splits `en--ltr` into the language tag and its base direction.  RDF 1.2
/// has two directions, `ltr` and `rtl`, both lower case: a tag with any
/// other suffix (`en--LTR`, `en--foo`) stays whole, without a direction, so
/// it is not mistaken for a valid one.
fn split_lang_dir(tag: &str) -> (&str, Option<Direction>) {
    match tag.split_once("--") {
        Some((lang, "ltr")) => (lang, Some(Direction::Ltr)),
        Some((lang, "rtl")) => (lang, Some(Direction::Rtl)),
        _ => (tag, None),
    }
}

fn strip_string_delimiters(text: &str) -> (&str, StringStyle) {
    if let Some(inner) = text
        .strip_prefix("\"\"\"")
        .and_then(|s| s.strip_suffix("\"\"\""))
    {
        (inner, StringStyle::DoubleLong)
    } else if let Some(inner) = text.strip_prefix("'''").and_then(|s| s.strip_suffix("'''")) {
        (inner, StringStyle::SingleLong)
    } else if let Some(inner) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        (inner, StringStyle::Double)
    } else if let Some(inner) = text.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        (inner, StringStyle::Single)
    } else {
        (text, StringStyle::Double)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse as crate_parse, sparql::parser as lang};

    fn parse(input: &str) -> Turtle {
        let (result, _) = crate_parse(lang::Rule::new(lang::SyntaxKind::QueryUnit), input);
        let root = result.syntax::<lang::Lang>();
        convert(&root)
    }

    fn parse_update(input: &str) -> Turtle {
        let (result, _) = crate_parse(lang::Rule::new(lang::SyntaxKind::UpdateUnit), input);
        let root = result.syntax::<lang::Lang>();
        convert(&root)
    }

    // ── helpers ──────────────────────────────────────────────────────────────

    fn prefixed(prefix: &str, value: &str) -> NamedNode {
        NamedNode::Prefixed {
            prefix: prefix.to_string(),
            value: value.to_string(),
            idx: 0,
            computed: None,
        }
    }

    fn nn_eq(a: &NamedNode, b: &NamedNode) -> bool {
        match (a, b) {
            (NamedNode::Full(s1, _), NamedNode::Full(s2, _)) => s1 == s2,
            (
                NamedNode::Prefixed {
                    prefix: p1,
                    value: v1,
                    ..
                },
                NamedNode::Prefixed {
                    prefix: p2,
                    value: v2,
                    ..
                },
            ) => p1 == p2 && v1 == v2,
            (NamedNode::A(_), NamedNode::A(_)) => true,
            (NamedNode::Invalid, NamedNode::Invalid) => true,
            _ => false,
        }
    }

    fn term_nn(t: &Term) -> &NamedNode {
        match t {
            Term::NamedNode(nn) => nn,
            other => panic!("expected NamedNode, got {:?}", other),
        }
    }

    fn term_var(t: &Term) -> &str {
        match t {
            Term::Variable(Variable(name, _)) => name.as_str(),
            other => panic!("expected Variable, got {:?}", other),
        }
    }

    fn term_lit(t: &Term) -> &Literal {
        match t {
            Term::Literal(l) => l,
            other => panic!("expected Literal, got {:?}", other),
        }
    }

    fn term_bn(t: &Term) -> &BlankNode {
        match t {
            Term::BlankNode(bn) => bn,
            other => panic!("expected BlankNode, got {:?}", other),
        }
    }

    // ── prologue ─────────────────────────────────────────────────────────────

    #[test]
    fn test_prefix_decl() {
        let doc = parse("PREFIX ex: <http://example.org/> SELECT * WHERE { ?s ?p ?o }");
        assert_eq!(doc.prefixes.len(), 1);
        assert_eq!(doc.prefixes[0].prefix.value(), "ex");
        assert!(nn_eq(
            doc.prefixes[0].value.value(),
            &NamedNode::Full("http://example.org/".to_string(), 0)
        ));
    }

    #[test]
    fn test_base_decl() {
        let doc = parse("BASE <http://example.org/> SELECT * WHERE { ?s ?p ?o }");
        let base = doc.base.as_ref().expect("base should be present");
        assert!(nn_eq(
            base.value().1.value(),
            &NamedNode::Full("http://example.org/".to_string(), 0)
        ));
    }

    #[test]
    fn test_multiple_prefixes() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> PREFIX foaf: <http://xmlns.com/foaf/0.1/> SELECT * WHERE { ?s ?p ?o }",
        );
        assert_eq!(doc.prefixes.len(), 2);
        assert_eq!(doc.prefixes[0].prefix.value(), "ex");
        assert_eq!(doc.prefixes[1].prefix.value(), "foaf");
    }

    // ── basic triple pattern with variables ──────────────────────────────────

    #[test]
    fn test_select_basic_triple_pattern() {
        let doc = parse("SELECT * WHERE { ?s ?p ?o }");
        assert_eq!(doc.triples.len(), 1);
        let t = doc.triples[0].value();
        assert_eq!(term_var(t.subject.value()), "s");
        assert_eq!(term_var(t.po[0].predicate.value()), "p");
        assert_eq!(term_var(t.po[0].object[0].value()), "o");
    }

    // ── triple pattern with IRIs ─────────────────────────────────────────────

    #[test]
    fn test_triple_with_iris() {
        let doc =
            parse("PREFIX ex: <http://example.org/> SELECT * WHERE { ex:alice ex:knows ex:bob }");
        assert_eq!(doc.triples.len(), 1);
        let t = doc.triples[0].value();
        assert!(nn_eq(term_nn(t.subject.value()), &prefixed("ex", "alice")));
        assert!(nn_eq(
            term_nn(t.po[0].predicate.value()),
            &prefixed("ex", "knows")
        ));
        assert!(nn_eq(
            term_nn(t.po[0].object[0].value()),
            &prefixed("ex", "bob")
        ));
    }

    // ── `a` shorthand ────────────────────────────────────────────────────────

    #[test]
    fn test_a_shorthand() {
        let doc =
            parse("PREFIX foaf: <http://xmlns.com/foaf/0.1/> SELECT * WHERE { ?x a foaf:Person }");
        let t = doc.triples[0].value();
        assert!(matches!(
            t.po[0].predicate.value(),
            Term::NamedNode(NamedNode::A(_))
        ));
    }

    // ── multiple triple patterns ─────────────────────────────────────────────

    #[test]
    fn test_multiple_triple_patterns() {
        let doc = parse("SELECT * WHERE { ?s ?p ?o . ?a ?b ?c }");
        assert_eq!(doc.triples.len(), 2);
        assert_eq!(term_var(doc.triples[0].subject.value()), "s");
        assert_eq!(term_var(doc.triples[1].subject.value()), "a");
    }

    // ── semicolon for multiple predicates ────────────────────────────────────

    #[test]
    fn test_semicolon_multiple_po() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> SELECT * WHERE { ?x ex:name ?name ; ex:age ?age }",
        );
        let t = doc.triples[0].value();
        assert_eq!(t.po.len(), 2);
        assert!(nn_eq(
            term_nn(t.po[0].predicate.value()),
            &prefixed("ex", "name")
        ));
        assert!(nn_eq(
            term_nn(t.po[1].predicate.value()),
            &prefixed("ex", "age")
        ));
    }

    // ── comma for multiple objects ───────────────────────────────────────────

    #[test]
    fn test_comma_multiple_objects() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> SELECT * WHERE { ?x ex:knows ex:alice , ex:bob }",
        );
        let t = doc.triples[0].value();
        assert_eq!(t.po[0].object.len(), 2);
    }

    // ── literals ─────────────────────────────────────────────────────────────

    #[test]
    fn test_string_literal() {
        let doc = parse("PREFIX ex: <http://example.org/> SELECT * WHERE { ?x ex:name \"Alice\" }");
        let t = doc.triples[0].value();
        assert_eq!(term_lit(t.po[0].object[0].value()).plain_string(), "Alice");
    }

    #[test]
    fn test_numeric_literal() {
        let doc = parse("PREFIX ex: <http://example.org/> SELECT * WHERE { ?x ex:age 30 }");
        let t = doc.triples[0].value();
        match term_lit(t.po[0].object[0].value()) {
            Literal::Numeric(n) => assert_eq!(n, "30"),
            other => panic!("expected Numeric, got {:?}", other),
        }
    }

    #[test]
    fn test_boolean_literal() {
        let doc = parse("PREFIX ex: <http://example.org/> SELECT * WHERE { ?x ex:active true }");
        let t = doc.triples[0].value();
        assert_eq!(*term_lit(t.po[0].object[0].value()), Literal::Boolean(true));
    }

    // ── blank nodes ──────────────────────────────────────────────────────────

    #[test]
    fn test_blank_node_property_list() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> SELECT * WHERE { ?x ex:knows [ ex:name \"Bob\" ] }",
        );
        let t = doc.triples[0].value();
        match term_bn(t.po[0].object[0].value()) {
            BlankNode::Unnamed(pos, _, _) => {
                assert_eq!(pos.len(), 1);
                assert!(nn_eq(
                    term_nn(pos[0].predicate.value()),
                    &prefixed("ex", "name")
                ));
            }
            other => panic!("expected Unnamed blank node, got {:?}", other),
        }
    }

    // ── CONSTRUCT queries ────────────────────────────────────────────────────

    #[test]
    fn test_construct_template_triples() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> CONSTRUCT { ?s ex:knows ?o } WHERE { ?s ex:knows ?o }",
        );
        // Both the CONSTRUCT template and WHERE clause produce triples
        assert!(doc.triples.len() >= 2);
    }

    // ── OPTIONAL / UNION (triples in nested patterns) ────────────────────────

    #[test]
    fn test_optional_triples_collected() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> SELECT * WHERE { ?x a ex:Person . OPTIONAL { ?x ex:name ?name } }",
        );
        // Main triple + OPTIONAL triple
        assert_eq!(doc.triples.len(), 2);
    }

    #[test]
    fn test_union_triples_collected() {
        let doc = parse(
            "PREFIX ex: <http://example.org/> SELECT * WHERE { { ?x ex:name ?n } UNION { ?x ex:label ?n } }",
        );
        assert_eq!(doc.triples.len(), 2);
    }

    // ── ASK query ────────────────────────────────────────────────────────────

    #[test]
    fn test_ask_query() {
        let doc = parse("PREFIX ex: <http://example.org/> ASK { ex:alice ex:knows ex:bob }");
        assert_eq!(doc.triples.len(), 1);
    }

    // ── mixed variables and IRIs ─────────────────────────────────────────────

    #[test]
    fn test_mixed_variables_and_iris() {
        let doc =
            parse("PREFIX ex: <http://example.org/> SELECT ?name WHERE { ex:alice ex:name ?name }");
        assert_eq!(doc.triples.len(), 1);
        let t = doc.triples[0].value();
        assert!(nn_eq(term_nn(t.subject.value()), &prefixed("ex", "alice")));
        assert_eq!(term_var(t.po[0].object[0].value()), "name");
    }

    // ── UPDATE queries ───────────────────────────────────────────────────────

    #[test]
    fn test_insert_data() {
        let doc = parse_update(
            "PREFIX ex: <http://example.org/> INSERT DATA { ex:alice ex:knows ex:bob }",
        );
        assert_eq!(doc.triples.len(), 1);
        let t = doc.triples[0].value();
        assert!(nn_eq(term_nn(t.subject.value()), &prefixed("ex", "alice")));
    }

    // ── SPARQL 1.2 ───────────────────────────────────────────────────────────

    fn assert_no_errors(input: &str, update: bool) {
        let root = if update {
            lang::SyntaxKind::UpdateUnit
        } else {
            lang::SyntaxKind::QueryUnit
        };
        let (result, _) = crate_parse(lang::Rule::new(root), input);
        assert_eq!(result.errors.len(), 0, "{input}: {:?}", result.errors);
    }

    fn term_reified(t: &Term) -> &ReifiedTriple {
        match t {
            Term::Reified(r) => r,
            other => panic!("expected reified triple, got {:?}", other),
        }
    }

    fn term_triple(t: &Term) -> &TripleTerm {
        match t {
            Term::TripleTerm(t) => t,
            other => panic!("expected triple term, got {:?}", other),
        }
    }

    #[test]
    fn test_version_decls() {
        let input = "VERSION \"1.2\" VERSION '1.2-basic' SELECT * { ?s ?p ?o }";
        assert_no_errors(input, false);
        let doc = parse(input);
        let versions: Vec<_> = doc.versions.iter().map(|v| v.value().as_str()).collect();
        assert_eq!(versions, ["1.2", "1.2-basic"]);
        assert_eq!(doc.versions[0].span(), &(0..13));
    }

    #[test]
    fn test_reified_triple_subject() {
        let input = "SELECT * { << ?s :p :o ~ :r >> :source ?g ; :q 1 }";
        assert_no_errors(input, false);
        let doc = parse(input);
        assert_eq!(doc.triples.len(), 1);
        let t = doc.triples[0].value();
        let r = term_reified(t.subject.value());
        assert_eq!(term_var(r.triple.subject.value()), "s");
        assert!(nn_eq(
            term_nn(r.triple.predicate.value()),
            &prefixed("", "p")
        ));
        assert!(nn_eq(term_nn(r.triple.object.value()), &prefixed("", "o")));
        let id = r.reifier.as_ref().unwrap().value().id.as_ref().unwrap();
        assert!(nn_eq(term_nn(id.value()), &prefixed("", "r")));
        assert_eq!(t.po.len(), 2);
        assert_eq!(&input[t.subject.span().clone()], "<< ?s :p :o ~ :r >>");
    }

    #[test]
    fn test_reified_triple_without_properties() {
        // `ReifiedTripleBlock ::= ReifiedTriple PropertyList`: the list may
        // be empty, in a template as in a pattern.
        let input = "CONSTRUCT { << :a :b :c >> . } WHERE { << ?a :b ?c ~ >> . }";
        assert_no_errors(input, false);
        let doc = parse(input);
        assert_eq!(doc.triples.len(), 2);
        for t in &doc.triples {
            term_reified(t.subject.value());
            assert!(t.po.is_empty());
        }
        let r = term_reified(doc.triples[1].subject.value());
        assert_eq!(r.reifier.as_ref().unwrap().value().id, None);
    }

    #[test]
    fn test_triple_terms_nest() {
        let input = "SELECT * { ?s :p <<( :a a <<( ?x :b \"c\"@en--ltr )>> )>> }";
        assert_no_errors(input, false);
        let doc = parse(input);
        let po = doc.triples[0].value().po[0].value();
        let outer = term_triple(po.object[0].value());
        assert!(matches!(
            outer.predicate.value(),
            Term::NamedNode(NamedNode::A(_))
        ));
        let inner = term_triple(outer.object.value());
        assert_eq!(term_var(inner.subject.value()), "x");
        match term_lit(inner.object.value()) {
            Literal::RDF(l) => {
                assert_eq!(l.lang.as_ref().unwrap().value(), "en");
                assert_eq!(l.direction, Some(Direction::Ltr));
            }
            other => panic!("expected a string, got {:?}", other),
        }
    }

    #[test]
    fn test_annotations_follow_their_object() {
        let input = "SELECT * { ?s :p :o1 , :o2 ~ :r {| :q ?v ; :w 1 |} ~ {| :z 2 |} }";
        assert_no_errors(input, false);
        let doc = parse(input);
        let po = doc.triples[0].value().po[0].value();
        assert_eq!(po.object.len(), 2);
        assert!(po.annotations_of(0).is_empty());
        let a = po.annotations_of(1);
        assert_eq!(a.len(), 4);
        match a[0].value() {
            Annotation::Reifier(r) => {
                assert!(nn_eq(
                    term_nn(r.id.as_ref().unwrap().value()),
                    &prefixed("", "r")
                ))
            }
            other => panic!("expected a reifier, got {:?}", other),
        }
        match a[1].value() {
            Annotation::Block(pos) => assert_eq!(pos.len(), 2),
            other => panic!("expected a block, got {:?}", other),
        }
        assert_eq!(a[2].value(), &Annotation::Reifier(Reifier { id: None }));
        assert!(matches!(a[3].value(), Annotation::Block(pos) if pos.len() == 1));
        // The object's span stops before its annotations.
        assert_eq!(&input[po.object[1].span().clone()], ":o2");
    }

    #[test]
    fn test_annotation_in_template() {
        let input = "CONSTRUCT { ?s :p ?o {| :source ?g |} } WHERE { GRAPH ?g { ?s :p ?o } }";
        assert_no_errors(input, false);
        let doc = parse(input);
        let po = doc.triples[0].value().po[0].value();
        assert!(matches!(po.annotations_of(0), [a] if matches!(a.value(), Annotation::Block(_))));
    }

    #[test]
    fn test_reified_triple_object_in_blank_node() {
        let input = "SELECT * { ?s :p [ :q << :a :b ?c >> ] }";
        assert_no_errors(input, false);
        let doc = parse(input);
        let object = doc.triples[0].value().po[0].value().object[0].value();
        match term_bn(object) {
            BlankNode::Unnamed(pos, _, _) => {
                let r = term_reified(pos[0].value().object[0].value());
                assert_eq!(term_var(r.triple.object.value()), "c");
                assert!(r.reifier.is_none());
            }
            other => panic!("expected a blank node property list, got {:?}", other),
        }
    }

    #[test]
    fn test_base_direction() {
        let lit = |input: &str| {
            let doc = parse(input);
            match term_lit(doc.triples[0].value().po[0].value().object[0].value()) {
                Literal::RDF(l) => (l.lang.as_ref().map(|l| l.value().clone()), l.direction),
                other => panic!("expected a string, got {:?}", other),
            }
        };
        let lang = |s: &str| Some(s.to_string());
        assert_eq!(
            lit("SELECT * { ?s ?p 'x'@en-GB--rtl }"),
            (lang("en-GB"), Some(Direction::Rtl))
        );
        assert_eq!(lit("SELECT * { ?s ?p 'x'@en }"), (lang("en"), None));
        // Only lower case `ltr` and `rtl` are base directions.
        assert_eq!(
            lit("SELECT * { ?s ?p 'x'@en--LTR }"),
            (lang("en--LTR"), None)
        );
        assert_eq!(
            lit("SELECT * { ?s ?p 'x'@en--foo }"),
            (lang("en--foo"), None)
        );
    }

    #[test]
    fn test_boolean_keywords_ignore_case() {
        let doc = parse("SELECT * { ?s ?p TRUE , False }");
        let objects = &doc.triples[0].value().po[0].value().object;
        assert_eq!(*term_lit(objects[0].value()), Literal::Boolean(true));
        assert_eq!(*term_lit(objects[1].value()), Literal::Boolean(false));
    }

    #[test]
    fn test_sparql12_expressions_and_values() {
        for input in [
            "SELECT * { ?s ?p ?o BIND(<<( ?s ?p ?o )>> AS ?t) FILTER(isTRIPLE(?t) && SUBJECT(?t) = ?s) }",
            "SELECT (TRIPLE(?s, ?p, ?o) AS ?t) (LANGDIR(?o) AS ?d) WHERE { ?s ?p ?o FILTER(hasLANG(?o) || !!hasLANGDIR(?o)) }",
            "SELECT (STRLANGDIR('x', 'en', 'ltr') AS ?x) (PREDICATE(?t) AS ?p) (OBJECT(?t) AS ?o) {}",
            "SELECT * { VALUES ?t { <<( :s :p <<( :a a 'b' )>> )>> UNDEF } }",
            "SELECT * { BIND(<<( :s :p <<( ?x :q 1 )>> )>> AS ?t) }",
            "SELECT * { ?s ?p \"\\u00e9\" , <http://ex/\\u00e9> }",
        ] {
            assert_no_errors(input, false);
        }
    }

    #[test]
    fn test_sparql12_updates() {
        let input = "INSERT DATA { << :a :b :c >> :p :o . :s :p :o ~ :r {| :y :z |} } ;
DELETE { ?s :p ?o } INSERT { ?s :q ?o {| :was :p |} } WHERE { ?s :p ?o ~ ?r }";
        assert_no_errors(input, true);
        let doc = parse_update(input);
        assert_eq!(doc.triples.len(), 5);
    }

    #[test]
    fn test_resolves_to_rdf_12() {
        // Constant data (INSERT DATA) resolves like Turtle 1.2: a reified
        // triple and an annotation each state `rdf:reifies` of a triple term.
        let input = "PREFIX : <http://ex/>
INSERT DATA { << :a :b :c ~ :r1 >> :p :o . :s :p 'x'@en--rtl ~ :r2 {| :q :v |} }";
        let doc = parse_update(input);
        let rdf = crate::resolve::resolve(&doc, None);
        assert!(rdf.errors.is_empty(), "{:?}", rdf.errors);
        let quads: Vec<String> = rdf
            .quads
            .iter()
            .map(|q| format!("{} {} {}", q.subject, q.predicate, q.object))
            .collect();
        let reifies = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies>";
        for expected in [
            format!("<http://ex/r1> {reifies} <<( <http://ex/a> <http://ex/b> <http://ex/c> )>>"),
            "<http://ex/r1> <http://ex/p> <http://ex/o>".to_string(),
            "<http://ex/s> <http://ex/p> \"x\"@en--rtl".to_string(),
            format!("<http://ex/r2> {reifies} <<( <http://ex/s> <http://ex/p> \"x\"@en--rtl )>>"),
            "<http://ex/r2> <http://ex/q> <http://ex/v>".to_string(),
        ] {
            assert!(
                quads.contains(&expected),
                "missing {expected} in {quads:#?}"
            );
        }
        assert_eq!(quads.len(), 5, "{quads:#?}");
    }

    #[test]
    fn test_recovers_unclosed_sparql12_brackets() {
        // Half-typed constructs close where the next statement starts; the
        // statement after them is untouched.
        for (input, expected) in [
            (
                "SELECT * { ?s :p :o {| :q :v . ?a :b :c }",
                "AnnotationClose",
            ),
            ("SELECT * { << ?s :p :o :q :v . ?a :b :c }", "ReifiedClose"),
            ("SELECT * { ?s :p <<( :a :b :c . ?a :b :c }", "TripleClose"),
        ] {
            let (result, _) = crate_parse(lang::Rule::new(lang::SyntaxKind::QueryUnit), input);
            let errors = format!("{:?}", result.errors);
            assert!(errors.contains(expected), "{input}: {errors}");
            let doc = convert(&result.syntax::<lang::Lang>());
            assert_eq!(doc.triples.len(), 2, "{input}");
            let last = doc.triples[1].value();
            assert_eq!(term_var(last.subject.value()), "a");
        }
    }

    #[test]
    fn test_stray_term_after_object_is_not_a_reifier() {
        // Inventing a `~` costs more than reading the term as another
        // object: a reifier is never required.
        let (result, _) = crate_parse(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            "SELECT * { ?s :p :o :r . }",
        );
        let doc = convert(&result.syntax::<lang::Lang>());
        assert!(doc.triples[0].value().po[0].value().annotations.is_empty());
    }

    // ── incremental parsing ───────────────────────────────────────────────────

    use crate::{IncrementalBias, PrevParseInfo, TokenTrait, parse_incremental};

    fn prev_info(text: &str) -> PrevParseInfo {
        let (_, tokens) = crate_parse(lang::Rule::new(lang::SyntaxKind::QueryUnit), text);
        let mut depth: i32 = 0;
        PrevParseInfo {
            tokens: tokens
                .iter()
                .map(|t| {
                    let d = depth.clamp(0, 255) as u8;
                    depth += t.kind.bracket_delta() as i32;
                    t.to_prev_token(d)
                })
                .collect(),
            had_errors: false,
            ..Default::default()
        }
    }

    /// Moving FILTER out of the top-level WHERE and into an OPTIONAL block.
    ///
    /// Before:
    /// ```sparql
    /// SELECT * WHERE {
    ///   OPTIONAL { ?person foaf:age ?age . }
    ///   FILTER(?name != "")
    /// }
    /// ```
    ///
    /// After:
    /// ```sparql
    /// SELECT * WHERE {
    ///   OPTIONAL { ?person foaf:age ?age .
    ///     FILTER(?name != "")
    ///   }
    /// }
    /// ```
    ///
    /// The after form is valid SPARQL. The test verifies the incremental parser
    /// does not get stuck preferring the old parse (where FILTER was a sibling
    /// of OPTIONAL at the top level) when the closing `}` of OPTIONAL now
    /// appears after FILTER.
    #[test]
    fn test_suggest_filter_moved_into_optional() {
        let before =
            "SELECT * WHERE {\n  OPTIONAL { ?person foaf:age ?age . }\n  FILTER(?name != \"\")\n}";
        let after = "SELECT * WHERE {\n  OPTIONAL { ?person foaf:age ?age .\n    FILTER(?name != \"\")\n  }\n}";

        let prev = prev_info(before);
        let bias = IncrementalBias::default();
        let (parse, _) = parse_incremental(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            after,
            Some(&prev),
            bias,
        );

        let errors: Vec<_> = parse.errors.iter().collect();
        assert_eq!(
            errors.len(),
            0,
            "valid SPARQL should parse without errors; got: {:?}",
            errors
        );

        let root = parse.syntax::<lang::Lang>();
        let doc = convert(&root);
        assert_eq!(
            doc.triples.len(),
            1,
            "should produce one triple (?person foaf:age ?age)"
        );
    }
}

#[cfg(test)]
mod demo_sim_tests {
    use crate::sparql::parser as lang;
    use crate::{IncrementalBias, parse_incremental};

    // Simulate demo flow: use parse_incremental's returned prev (not crate_parse)
    #[test]
    fn test_suggest_filter_moved_demo_flow() {
        let before =
            "SELECT * WHERE {\n  OPTIONAL { ?person foaf:age ?age . }\n  FILTER(?name != \"\")\n}";
        let after = "SELECT * WHERE {\n  OPTIONAL { ?person foaf:age ?age .\n    FILTER(?name != \"\")\n  }\n}";

        // First parse: no prev (as in demo on initial load)
        let (_, prev) = parse_incremental(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            before,
            None,
            IncrementalBias::default(),
        );

        // Second parse: use the prev from the first parse (as in demo on edit)
        let (parse, _) = parse_incremental(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            after,
            Some(&prev),
            IncrementalBias::default(),
        );

        let errors: Vec<_> = parse.errors.iter().collect();
        assert_eq!(
            errors.len(),
            0,
            "demo flow: valid SPARQL should parse without errors; got: {:?}",
            errors
        );
    }
}

#[cfg(test)]
mod real_demo_tests {
    use crate::sparql::parser as lang;
    use crate::{IncrementalBias, parse_incremental};

    #[test]
    fn test_suggest_filter_moved_real_demo() {
        let before = r#"
PREFIX ex: <http://example.org/>
PREFIX foaf: <http://xmlns.com/foaf/0.1/>

SELECT ?person ?name ?age
WHERE {
  ?person a foaf:Person ;
          foaf:name ?name .
  OPTIONAL { ?person foaf:age ?age . }
  FILTER(?name != "")
}
ORDER BY ?name"#;

        let after_1 = r#"
PREFIX ex: <http://example.org/>
PREFIX foaf: <http://xmlns.com/foaf/0.1/>

SELECT ?person ?name ?age
WHERE {
  ?person a foaf:Person ;
          foaf:name ?name .
  OPTIONAL { ?person foaf:age ?age . 
  FILTER(?name != "")
}
ORDER BY ?name"#;

        let after_2 = r#"
PREFIX ex: <http://example.org/>
PREFIX foaf: <http://xmlns.com/foaf/0.1/>

SELECT ?person ?name ?age
WHERE {
  ?person a foaf:Person ;
          foaf:name ?name .
  OPTIONAL { ?person foaf:age ?age . 
  FILTER(?name != "")}
}
ORDER BY ?name"#;

        // Simulate demo: first parse with no prev, then incremental
        let (_, prev) = parse_incremental(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            before,
            None,
            IncrementalBias::default(),
        );

        let (_, prev) = parse_incremental(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            after_1,
            Some(&prev),
            IncrementalBias::default(),
        );
        let (parse, _) = parse_incremental(
            lang::Rule::new(lang::SyntaxKind::QueryUnit),
            after_2,
            Some(&prev),
            IncrementalBias::default(),
        );

        let errors: Vec<_> = parse.errors.iter().collect();
        assert_eq!(
            errors.len(),
            0,
            "real demo: valid SPARQL should parse without errors; got: {:?}",
            errors
        );
    }
}

#[cfg(test)]
mod multi_step_tests {
    use crate::sparql::parser as lang;
    use crate::{IncrementalBias, parse_incremental};

    #[test]
    fn test_filter_move_via_intermediate_delete() {
        // Step 1: the valid "before" state
        let step1 = "\
PREFIX ex: <http://example.org/>
PREFIX foaf: <http://xmlns.com/foaf/0.1/>

SELECT ?person ?name ?age
WHERE {
  ?person a foaf:Person ;
          foaf:name ?name .
  OPTIONAL { ?person foaf:age ?age . }
  FILTER(?name != \"\")
}
ORDER BY ?name";

        // Step 2: user removes the OPTIONAL closing `}` (invalid intermediate)
        let step2 = "\
PREFIX ex: <http://example.org/>
PREFIX foaf: <http://xmlns.com/foaf/0.1/>

SELECT ?person ?name ?age
WHERE {
  ?person a foaf:Person ;
          foaf:name ?name .
  OPTIONAL { ?person foaf:age ?age . 
  FILTER(?name != \"\")
}
ORDER BY ?name";

        // Step 3: user places `}` after FILTER (valid final state)
        let step3 = "\
PREFIX ex: <http://example.org/>
PREFIX foaf: <http://xmlns.com/foaf/0.1/>

SELECT ?person ?name ?age
WHERE {
  ?person a foaf:Person ;
          foaf:name ?name .
  OPTIONAL { ?person foaf:age ?age . 
  FILTER(?name != \"\")}
}
ORDER BY ?name";

        let bias = IncrementalBias::default();
        let rule = || lang::Rule::new(lang::SyntaxKind::QueryUnit);

        let (parse1, prev1) = parse_incremental(rule(), step1, None, bias);
        eprintln!("Step 1 errors: {:?}", parse1.errors);

        let (parse2, prev2) = parse_incremental(rule(), step2, Some(&prev1), bias);
        eprintln!("Step 2 errors: {:?}", parse2.errors);

        // Show what depths the intermediate parse assigned to FILTER tokens
        for tok in &prev2.tokens {
            if tok.text.contains("FILTER") || tok.text == "(" {
                eprintln!(
                    "  token {:?} fp={:?} depth={}",
                    tok.text,
                    tok.fingerprint.is_some(),
                    tok.depth
                );
            }
        }

        let (parse3, _) = parse_incremental(rule(), step3, Some(&prev2), bias);
        let errors: Vec<_> = parse3.errors.iter().collect();
        eprintln!("Step 3 errors: {:?}", errors);
        assert_eq!(
            errors.len(),
            0,
            "three-step edit: valid SPARQL should parse without errors; got: {:?}",
            errors
        );
    }
}
