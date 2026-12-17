#![doc = include_str!("../README.md")]

use std::borrow::Borrow;
use std::fmt::Debug;
use std::hash::Hash;
use std::ops::{Deref, DerefMut};

use logos::{Lexer, Logos};
pub use parser::*;

mod a_star;
mod incremental;
pub use a_star::Fingerprint;
pub use a_star::ParseMode;
pub use a_star::ParserTrait;
pub use a_star::SplitScope;
#[doc(hidden)]
pub use a_star::{
    CONSTRUCT_DELETE, CONSTRUCT_DELETE_MORE, CONSTRUCT_INSERT, DEFAULT_LOCAL_WINDOW, Engine, last_commits,
    last_iterations,
};
pub mod list;
pub mod model;
pub mod format;
#[macro_use]
mod rdf_format;
pub mod jsonld;
pub mod n3;
pub mod ntriples;
mod parser;
pub mod resolve;
pub mod sparql;
pub mod trig;
pub mod turtle;
pub mod util;

#[derive(Debug, Clone)]
pub struct Spanned<T>(pub T, pub std::ops::Range<usize>);
impl<T> Default for Spanned<T>
where
    T: Default,
{
    fn default() -> Self {
        Self(T::default(), 0..1)
    }
}
impl Borrow<str> for Spanned<String> {
    #[inline]
    fn borrow(&self) -> &str {
        &self[..]
    }
}

impl<T> Deref for Spanned<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for Spanned<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T: PartialEq> PartialEq for Spanned<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq(&other.0)
    }
}
impl<T: std::hash::Hash> std::hash::Hash for Spanned<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state)
    }
}
impl<T: PartialEq> Eq for Spanned<T> {}

impl<T> Spanned<T> {
    pub fn into_value(self) -> T {
        self.0
    }
    pub fn into_span(self) -> std::ops::Range<usize> {
        self.1
    }
    pub fn value(&self) -> &T {
        &self.0
    }
    pub fn value_mut(&mut self) -> &mut T {
        &mut self.0
    }
    pub fn span(&self) -> &std::ops::Range<usize> {
        &self.1
    }

    pub fn map<O>(self, f: impl Fn(T) -> O) -> Spanned<O> {
        Spanned(f(self.0), self.1)
    }
    pub fn map_ref<'a, O: 'a>(&'a self, f: impl Fn(&'a T) -> O) -> Spanned<O> {
        Spanned(f(&self.0), self.1.clone())
    }
    pub fn as_ref(&self) -> Spanned<&T> {
        Spanned(&self.0, self.1.clone())
    }
    pub fn try_map_ref<'a, O>(&'a self, f: impl FnOnce(&'a T) -> Option<O>) -> Option<Spanned<O>> {
        f(&self.0).map(|v| Spanned(v, self.1.clone()))
    }
    pub fn try_map<O>(self, f: impl FnOnce(T) -> Option<O>) -> Option<Spanned<O>> {
        f(self.0).map(|v| Spanned(v, self.1))
    }
}

impl<T> Spanned<Option<T>> {
    pub fn transpose(self) -> Option<Spanned<T>> {
        self.0.map(|inner| Spanned(inner, self.1))
    }
}

pub fn spanned<T>(t: T, span: std::ops::Range<usize>) -> Spanned<T> {
    Spanned(t, span)
}

pub trait TokenTrait:
    Debug + Clone + Into<rowan::SyntaxKind> + From<rowan::SyntaxKind> + PartialEq + Eq + Hash + 'static
{
    const ERROR: Self;
    const ROOT: Self;

    fn branch(&self) -> u32;

    fn skips(&self) -> bool;

    fn starting_tokens(&self) -> &'static [Self];
    fn ending_tokens(&self) -> &'static [Self];

    /// Whether this rule can start with `tok`, or match nothing: whether it
    /// can make progress without an error when `tok` is the current token.
    /// Lets fast mode drop a branch as soon as it is pushed.  Defaults to
    /// `true`.
    fn can_start_with(&self, _tok: &Self) -> bool {
        true
    }


    /// Penalty for inventing this construct during recovery: entering the
    /// rule and inserting its first token instead of matching one.  Set per
    /// rule in the grammar's `=== construct_cost ===` section; only the
    /// search charges it (see `CONSTRUCT_INSERT`).
    fn construct_cost(&self) -> isize {
        0
    }

    /// Bracket nesting delta for this token kind.
    ///
    /// Returns +1 for opening brackets (`{`, `[`, `(`), -1 for closing
    /// brackets (`}`, `]`, `)`), and 0 for all other tokens.  Used by the
    /// incremental A* to track the bracket nesting depth at which each token
    /// was parsed, enabling a one-time "context-shift" cost when a block of
    /// tokens moves to a different nesting level between edits.
    fn bracket_delta(&self) -> i8 {
        0
    }
}

pub fn tokenize<'a, K>(text: &'a str) -> Vec<FatToken<K>>
where
    K: TokenTrait + Logos<'a, Source = str>,
    <K as Logos<'a>>::Extras: Default,
{
    let mut lexer: Lexer<'a, K> = Lexer::new(text);
    let mut tokens: Vec<FatToken<K>> = Vec::new();
    while let Some(t) = lexer.next() {
        let kind = t.unwrap_or(K::ERROR);
        let span = lexer.span();
        if kind == K::ERROR {
            if let Some(last) = tokens.last_mut() {
                if last.kind == K::ERROR {
                    let start = last.range.start;
                    last.extend_to(span.end, text[start..span.end].to_string());
                    continue;
                }
            }
        }
        tokens.push(FatToken::new(kind, span.clone(), text[span].to_string()));
    }
    tokens
}

pub fn parse<'a, T: a_star::ParserTrait + 'static>(
    root: T,
    text: &'a str,
) -> (Parse, Vec<FatToken<T::Kind>>)
where
    T::Kind: Logos<'a, Source = str>,
    <<T as a_star::ParserTrait>::Kind as Logos<'a>>::Extras: Default,
{
    let mut tokens = tokenize::<T::Kind>(text);
    let list = a_star::a_star(
        root,
        &tokens,
        IncrementalBias::default(),
        a_star::DEFAULT_MAX_ITERATIONS,
    );
    let parse = Parse::from_steps(&mut tokens, list);
    (parse, tokens)
}

/// Parses `text` in non-fault-tolerant fast mode.
///
/// Returns `Some((parse, tokens))` when the document is error-free, or `None`
/// if any token could not be matched.  Use this when you know the document is
/// correct and want maximum throughput — no error-recovery branches are
/// explored, no prevInfo fingerprints are tracked, and no heuristic is
/// precomputed.
pub fn parse_fast<'a, T: a_star::ParserTrait + 'static>(
    root: T,
    text: &'a str,
) -> Option<(Parse, Vec<FatToken<T::Kind>>)>
where
    T::Kind: Logos<'a, Source = str>,
    <<T as a_star::ParserTrait>::Kind as Logos<'a>>::Extras: Default,
{
    let mut tokens = tokenize::<T::Kind>(text);
    let list = a_star::a_star_fast(root, &tokens)?;
    let parse = Parse::from_steps(&mut tokens, list);
    Some((parse, tokens))
}

/// A single token from a previous parse, carrying the text, fingerprint, and
/// bracket nesting depth needed for incremental re-parsing.
pub struct PrevToken {
    pub text: String,
    pub fingerprint: Option<Fingerprint>,
    /// Bracket nesting depth at which this token was parsed (0 = top level).
    /// Used by the incremental A* to detect context-shifts (a block of tokens
    /// moving to a different nesting level) and charge for them only once.
    pub depth: u8,
}

/// Information from a previous parse needed for incremental re-parsing.
#[derive(Default)]
pub struct PrevParseInfo {
    pub tokens: Vec<PrevToken>,
    /// Whether the previous parse produced any errors.  When true, stored
    /// bracket depths are not used for conflict classification (they may be
    /// misleading due to error-recovery changing the grammar context), so
    /// fingerprint conflicts are treated as free-pass rather than +50 role
    /// conflicts.
    pub had_errors: bool,
    /// The previous parse's steps and parser checkpoints, so the next parse
    /// can reuse the parts before and after an edit.
    memo: incremental::Memo,
    /// Per token: whether its fingerprint comes from a parse in which its
    /// top-level unit had no errors (see `anchor_history`).  Empty when not
    /// known.
    anchored: Vec<bool>,
    /// Per token: the token before it in its top-level unit, if any (see
    /// `unit_predecessors`), anchored like the roles.  Empty when not known.
    unit_pred: Vec<Option<u32>>,
    /// Per token with a `unit_pred`: where the two met in the tree, as
    /// `(up, down)`: the rule levels from the token before it up to the
    /// smallest rule node holding both, and from there down to this token.
    unit_lca: Vec<(u16, u16)>,
}

impl PrevParseInfo {
    /// Previous-parse info carrying only token roles, without the steps and
    /// checkpoints `parse_incremental` records for reusing unchanged parts.
    pub fn new(tokens: Vec<PrevToken>, had_errors: bool) -> Self {
        Self {
            tokens,
            had_errors,
            memo: Default::default(),
            anchored: Vec::new(),
            unit_pred: Vec::new(),
            unit_lca: Vec::new(),
        }
    }
}

/// Role-preservation bias applied in the A* search during incremental
/// re-parsing.  When a token's previous `TermType` (Subject/Predicate/Object)
/// agrees with the current parse context, cost is reduced by `strength`
/// (a discount on the otherwise free match); when it conflicts, cost is
/// increased by `strength` (a penalty).
#[derive(Debug, Clone, Copy)]
pub struct IncrementalBias {
    /// Magnitude of the role-agreement bonus and role-conflict penalty.
    /// Agreement: cost -= strength.  Conflict: cost += strength.
    /// Must be > 0; use 0 to disable incremental bias entirely.
    pub strength: isize,
}

impl Default for IncrementalBias {
    fn default() -> Self {
        Self { strength: 1 }
    }
}

/// Search limits and bias for [`parse_incremental_with`].
#[derive(Debug, Clone, Copy)]
pub struct ParseOptions {
    pub bias: IncrementalBias,
    /// Wall-clock budget for the fault-tolerant search.  When it runs out the
    /// search stops and returns the best parse it has: one that reached the
    /// end of the input if any did, otherwise the path that got furthest,
    /// with the remaining tokens as errors.  `None`: no time limit.
    pub time_budget: Option<std::time::Duration>,
    /// Heap pops before the fault-tolerant search stops the same way.
    pub max_iterations: usize,
    /// How the fault-tolerant search recovers from errors: one pruned search
    /// for the cheapest parse (`Engine::Global`, the default), the same
    /// search without pruning (`Engine::Exact`), or a repair per error
    /// (`Engine::Local`).
    pub engine: Engine,
    /// Which statement splits a repair pays for: any rule node that held two
    /// neighbouring unchanged tokens (`SplitScope::Subtree`, the default), or
    /// a new top-level unit only (`SplitScope::Unit`, rdf-parsers 0.6.0).
    pub split: SplitScope,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            bias: IncrementalBias::default(),
            time_budget: None,
            max_iterations: a_star::DEFAULT_MAX_ITERATIONS,
            engine: Engine::Global,
            split: SplitScope::default(),
        }
    }
}

/// Re-parses `text`, reusing what it can of the previous parse `prev`.
///
/// The parts of the document before and after the edit are not parsed again:
/// the search resumes from a parser checkpoint shortly before the first
/// changed token, and once it reaches the state the previous parse was in at
/// a token after the last change, it completes with the previous parse's
/// steps.  So the work scales with the size of the edit, not the document.
///
/// The edited region is first parsed in fast (non-fault-tolerant) mode; only
/// if that fails does the fault-tolerant search run.  In that case unchanged
/// tokens carry their fingerprint from `prev`, and `bias` steers the search
/// towards parses where they keep their previous role.
pub fn parse_incremental<'a, T: a_star::ParserTrait + Clone + 'static>(
    root: T,
    text: &'a str,
    prev: Option<&PrevParseInfo>,
    bias: IncrementalBias,
) -> (Parse, PrevParseInfo)
where
    T::Kind: Logos<'a, Source = str>,
    <<T as a_star::ParserTrait>::Kind as Logos<'a>>::Extras: Default,
{
    parse_incremental_with(root, text, prev, ParseOptions { bias, ..Default::default() })
}

/// [`parse_incremental`] with search limits: see [`ParseOptions`].
pub fn parse_incremental_with<'a, T: a_star::ParserTrait + Clone + 'static>(
    root: T,
    text: &'a str,
    prev: Option<&PrevParseInfo>,
    options: ParseOptions,
) -> (Parse, PrevParseInfo)
where
    T::Kind: Logos<'a, Source = str>,
    <<T as a_star::ParserTrait>::Kind as Logos<'a>>::Extras: Default,
{
    let deadline = options.time_budget.map(|b| std::time::Instant::now() + b);
    let bias = options.bias;
    let mut tokens = tokenize::<T::Kind>(text);
    let old_texts: Vec<&str> = prev
        .map(|p| p.tokens.iter().map(|t| t.text.as_str()).collect())
        .unwrap_or_default();
    // Borrowed from `text`, not `tokens`, which the search below mutates.
    let new_texts: Vec<&str> = tokens.iter().map(|t| &text[t.range.clone()]).collect();
    let reuse =
        prev.and_then(|p| incremental::Reuse::plan(&p.memo, &old_texts, &new_texts, false));

    let found = a_star::search(
        root.clone(),
        &tokens,
        ParseMode::Fast,
        IncrementalBias { strength: 0 },
        usize::MAX,
        reuse.as_ref(),
        None,
        Engine::Global,
        SplitScope::Unit,
    );
    let (list, memo) = match found {
        Some(found) => found.finish(reuse.as_ref()),
        None => {
            // The fault-tolerant search may also resume after an earlier,
            // unchanged error, so an edit below it is not parsed from there.
            let reuse =
                prev.and_then(|p| incremental::Reuse::plan(&p.memo, &old_texts, &new_texts, true));
            if let Some(prev) = prev {
                let unchanged = unchanged_tokens(&old_texts, &new_texts);
                let mut kept = vec![false; old_texts.len()];
                for &(old, _) in &unchanged {
                    kept[old] = true;
                }
                let unit_pred = |i: usize| prev.unit_pred.get(i).copied().flatten().map(|p| p as usize);
                let unit_lca = |i: usize| prev.unit_lca.get(i).copied().unwrap_or_default();
                // The last unchanged non-trivia token so far (old index).
                let mut last_old: Option<usize> = None;
                let mut links: Vec<(u16, u16)> = Vec::new();
                for (old, new) in unchanged {
                    if !tokens[new].kind.skips() {
                        // The nearest token before this one in its unit that
                        // is still there: tokens edited away (a name being
                        // typed) are skipped.
                        let mut pred = unit_pred(old);
                        links.clear();
                        links.push(unit_lca(old));
                        while let Some(p) = pred.filter(|&p| !kept[p]) {
                            links.push(unit_lca(p));
                            pred = unit_pred(p);
                        }
                        let linked = pred.is_some() && pred == last_old;
                        tokens[new].set_unit_linked(linked);
                        if linked {
                            tokens[new].set_link_up(levels_up(&links));
                        }
                        last_old = Some(old);
                    }
                    let prev_tok = &prev.tokens[old];
                    tokens[new].set_old_kind(prev_tok.fingerprint);
                    tokens[new].set_old_depth(Some(prev_tok.depth));
                    // Unknown (no anchoring info): count the role as clean,
                    // which keeps the token's full deletion cost.
                    tokens[new].set_clean_role(prev.anchored.get(old).copied().unwrap_or(true));
                }
            }
            a_star::search(
                root,
                &tokens,
                ParseMode::FaultTolerant,
                bias,
                options.max_iterations,
                reuse.as_ref(),
                deadline,
                options.engine,
                options.split,
            )
            .map(|found| found.finish(reuse.as_ref()))
            .unwrap_or_default()
        }
    };
    drop(reuse);

    let parse = Parse::from_steps(&mut tokens, list);
    let had_errors = parse.errors.len() > 0;
    // Each token's bracket depth in this parse (`from_steps` records it for
    // every token the parse consumed), which is what the next search
    // compares against: a bracket the repair inserted counts, a deleted one
    // does not.  The text's own depth stands in for tokens the parse did
    // not consume.
    let mut depth: i32 = 0;
    let mut prev_tokens: Vec<PrevToken> = tokens
        .iter()
        .map(|t| {
            let d = t.old_depth().unwrap_or(depth.clamp(0, 255) as u8);
            depth += t.kind.bracket_delta() as i32;
            t.to_prev_token(d)
        })
        .collect();
    let (mut unit_pred, mut unit_lca) =
        unit_predecessors::<T::Kind>(&parse.green_node, tokens.len()).unwrap_or_default();
    let anchored = match settled_tokens::<T::Kind>(&parse.green_node, tokens.len()) {
        Some(settled) => anchor_history(
            prev,
            &old_texts,
            &new_texts,
            settled,
            &mut prev_tokens,
            &mut unit_pred,
            &mut unit_lca,
        ),
        None => Vec::new(),
    };
    let prev = PrevParseInfo {
        tokens: prev_tokens,
        had_errors,
        memo,
        anchored,
        unit_pred,
        unit_lca,
    };
    (parse, prev)
}

/// Per token, trivia included: whether the top-level unit it belongs to (a
/// child of the root, or of the root's only child node, e.g. a Turtle
/// statement) parsed without errors.  `None` if the tree does not hold
/// exactly `n_tokens` tokens.
fn settled_tokens<K: TokenTrait>(green: &rowan::GreenNode, n_tokens: usize) -> Option<Vec<bool>> {
    use rowan::{GreenNodeData, NodeOrToken};
    let error: rowan::SyntaxKind = K::ERROR.into();
    fn has_error(n: &GreenNodeData, error: rowan::SyntaxKind) -> bool {
        n.kind() == error
            || n.children().any(|c| match c {
                NodeOrToken::Node(n) => has_error(n, error),
                NodeOrToken::Token(t) => t.kind() == error,
            })
    }
    fn leaves(n: &GreenNodeData, ok: bool, out: &mut Vec<bool>) {
        for c in n.children() {
            match c {
                NodeOrToken::Node(n) => leaves(n, ok, out),
                NodeOrToken::Token(_) => out.push(ok),
            }
        }
    }
    let mut out = Vec::with_capacity(n_tokens);
    let mut nodes = green.children().filter_map(|c| c.into_node());
    let wrapper = match (nodes.next(), nodes.next()) {
        (Some(only), None) if only.kind() != error => Some(only),
        _ => None,
    };
    for c in green.children() {
        match c {
            NodeOrToken::Node(n) if wrapper.is_some_and(|w| std::ptr::eq(w, n)) => {
                for u in n.children() {
                    match u {
                        NodeOrToken::Node(u) => leaves(u, !has_error(u, error), &mut out),
                        NodeOrToken::Token(t) => out.push(t.kind() != error),
                    }
                }
            }
            NodeOrToken::Node(n) => leaves(n, !has_error(n, error), &mut out),
            NodeOrToken::Token(t) => out.push(t.kind() != error),
        }
    }
    (out.len() == n_tokens).then_some(out)
}

/// Per token, trivia included: the index of the token before it in its
/// top-level unit (a child node of the root, such as a Turtle statement),
/// trivia skipped.  `None` for trivia, for the first token of a unit and for
/// tokens outside any unit (deleted between units).  With it, where the two
/// tokens meet in the tree: `(up, down)`, the rule levels from the token
/// before up to the smallest rule node that holds both, and from there down
/// to the token (`(0, 0)` without a token before).  Levels count the rules
/// of the search's stack: a node that only wraps its one token of the same
/// kind (a token matched inline, or by its own token rule) and an error
/// node around a deleted token are no level.  `None` overall if the tree
/// does not hold exactly `n_tokens` tokens.
fn unit_predecessors<K: TokenTrait>(
    green: &rowan::GreenNode,
    n_tokens: usize,
) -> Option<(Vec<Option<u32>>, Vec<(u16, u16)>)> {
    use rowan::{GreenNodeData, NodeOrToken};
    let error: rowan::SyntaxKind = K::ERROR.into();
    fn is_rule(n: &GreenNodeData, error: rowan::SyntaxKind) -> bool {
        let mut children = n.children();
        let wrapper = matches!(
            (children.next(), children.next()),
            (Some(NodeOrToken::Token(t)), None) if t.kind() == n.kind()
        );
        n.kind() != error && !wrapper
    }
    /// The walk through one unit: the last token, its level, and the
    /// lowest level the walk has been at since.
    struct Walk {
        last: Option<(u32, u16)>,
        low: u16,
    }
    fn leaves<K: TokenTrait>(
        n: &GreenNodeData,
        level: u16,
        error: rowan::SyntaxKind,
        walk: &mut Walk,
        out: &mut (Vec<Option<u32>>, Vec<(u16, u16)>),
    ) {
        for c in n.children() {
            match c {
                NodeOrToken::Node(c) => {
                    let inner = level.saturating_add(is_rule(c, error) as u16);
                    leaves::<K>(c, inner, error, walk, out);
                    walk.low = walk.low.min(level);
                }
                NodeOrToken::Token(t) if K::from(t.kind()).skips() => {
                    out.0.push(None);
                    out.1.push((0, 0));
                }
                NodeOrToken::Token(_) => {
                    out.0.push(walk.last.map(|(i, _)| i));
                    out.1.push(walk.last.map_or((0, 0), |(_, l)| (l - walk.low, level - walk.low)));
                    walk.last = Some((out.0.len() as u32 - 1, level));
                    walk.low = level;
                }
            }
        }
    }
    let mut out = (Vec::with_capacity(n_tokens), Vec::with_capacity(n_tokens));
    for c in green.children() {
        match c {
            NodeOrToken::Node(n) if n.kind() != error => {
                let mut walk = Walk { last: None, low: u16::MAX };
                // The root is level 1, as the root rule is the stack's first.
                leaves::<K>(n, 1 + is_rule(n, error) as u16, error, &mut walk, &mut out)
            }
            NodeOrToken::Node(n) => {
                let k = count_tokens(n);
                out.0.extend(std::iter::repeat_n(None, k));
                out.1.extend(std::iter::repeat_n((0, 0), k));
            }
            NodeOrToken::Token(_) => {
                out.0.push(None);
                out.1.push((0, 0));
            }
        }
    }
    (out.0.len() == n_tokens).then_some(out)
}

/// `SplitScope::Subtree`: how many rule levels above an unchanged token `a`
/// the smallest rule node was that held both it and a later token `b` it is
/// linked to, from the links `(up, down)` of the tokens between them in the
/// history (see `unit_predecessors`), `b`'s first: `a`'s successors were
/// edited away.  The node holding a run of tokens is the highest of the
/// nodes holding each neighbouring pair.  Levels are relative to `a`, so
/// links from different parses (see `anchor_history`) combine.
fn levels_up(links: &[(u16, u16)]) -> u16 {
    let (mut level, mut low) = (0i32, 0i32);
    for &(up, down) in links.iter().rev() {
        let join = level - up as i32;
        low = low.min(join);
        level = join + down as i32;
    }
    (-low).clamp(0, u16::MAX as i32) as u16
}

fn count_tokens(n: &rowan::GreenNodeData) -> usize {
    n.children()
        .map(|c| match c {
            rowan::NodeOrToken::Node(n) => count_tokens(n),
            rowan::NodeOrToken::Token(_) => 1,
        })
        .sum()
}

/// History that holds up while a statement is broken.  A token whose
/// top-level unit parsed cleanly takes its role from this parse.  A token in
/// a broken unit that is unchanged since the previous version keeps the role
/// it was last given by a clean parse of its unit, if it ever had one;
/// otherwise it takes its role from this parse, as before.  So a bad recovery
/// in one keystroke is not carried into the next ones, and the roles of a
/// statement being edited keep pointing at the last version in which it was
/// whole.  Returns, per token, whether its role is such a clean one.
fn anchor_history(
    prev: Option<&PrevParseInfo>,
    old_texts: &[&str],
    new_texts: &[&str],
    mut anchored: Vec<bool>,
    out: &mut [PrevToken],
    unit_pred: &mut [Option<u32>],
    unit_lca: &mut [(u16, u16)],
) -> Vec<bool> {
    let Some(prev) = prev.filter(|p| p.anchored.len() == p.tokens.len()) else {
        return anchored;
    };
    let (n, o) = (new_texts.len(), old_texts.len());
    let prefix = old_texts.iter().zip(new_texts).take_while(|(a, b)| a == b).count();
    let suffix = old_texts
        .iter()
        .rev()
        .zip(new_texts.iter().rev())
        .take(o.min(n) - prefix)
        .take_while(|(a, b)| a == b)
        .count();
    for i in 0..n {
        if anchored[i] {
            continue;
        }
        let j = if i < prefix {
            i
        } else if i >= n - suffix {
            i + o - n
        } else {
            continue;
        };
        if prev.anchored[j] {
            out[i].fingerprint = prev.tokens[j].fingerprint;
            out[i].depth = prev.tokens[j].depth;
            // The predecessor keeps its place if it is unchanged too (before
            // or after the edit); otherwise it is gone.
            if let Some(u) = unit_pred.get_mut(i) {
                *u = prev.unit_pred.get(j).copied().flatten().and_then(|p| {
                    let p = p as usize;
                    if p < prefix {
                        Some(p as u32)
                    } else {
                        (p >= o - suffix).then(|| (p + n - o) as u32)
                    }
                });
            }
            if let Some(l) = unit_lca.get_mut(i) {
                *l = prev.unit_lca.get(j).copied().unwrap_or_default();
            }
            anchored[i] = true;
        }
    }
    anchored
}

/// `(old index, new index)` of each token that is unchanged between the
/// previous and the new token list.  Unchanged tokens carry their old
/// fingerprint and depth into the fault-tolerant search, which then prefers
/// parses where they keep their previous role.
fn unchanged_tokens(old_texts: &[&str], new_texts: &[&str]) -> Vec<(usize, usize)> {
    use similar::{Algorithm, DiffOp, capture_diff_slices};
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, old_texts, new_texts) {
        if let DiffOp::Equal {
            old_index,
            new_index,
            len,
        } = op
        {
            out.extend((0..len).map(|i| (old_index + i, new_index + i)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turtle::{Rule, SyntaxKind};

    /// `(text, predecessor's text, (up, down))` of each linked token.
    fn links(text: &str) -> Vec<(String, String, (u16, u16))> {
        let (parse, tokens) = parse_fast(Rule::new(SyntaxKind::TurtleDoc), text).unwrap();
        let (pred, lca) = unit_predecessors::<SyntaxKind>(&parse.green_node, tokens.len()).unwrap();
        (0..tokens.len())
            .filter_map(|i| pred[i].map(|p| (tokens[i].text().into(), tokens[p as usize].text().into(), lca[i])))
            .collect()
    }

    /// Levels count the rules of the search's stack (the root is 1, a
    /// token's own node is none): `ex:a` sits at 6 (Statement, Triples,
    /// Subject, Iri, PrefixedName), `ex:p` and `ex:q` at 8, `;` at 4
    /// (PredicateObjectList), `(` at 7 (Collection), `.` at 2.
    #[test]
    fn links_record_where_two_tokens_meet() {
        let got = links("ex:a ex:p ex:o ; ex:q ( ex:r ) .\nex:s ex:t ex:u .\n");
        let want = [
            ("ex:p", "ex:a", (3, 5)), // Triples
            ("ex:o", "ex:p", (4, 4)), // PredicateObjectList
            (";", "ex:o", (4, 0)),
            ("ex:q", ";", (0, 4)),
            ("(", "ex:q", (4, 3)),
            ("ex:r", "(", (0, 3)), // Collection
            (")", "ex:r", (3, 0)),
            (".", ")", (5, 0)), // Statement
            ("ex:t", "ex:s", (3, 5)), // a new statement: no link from `.`
            ("ex:u", "ex:t", (4, 4)),
            (".", "ex:u", (6, 0)),
        ];
        let want: Vec<_> = want.iter().map(|&(a, b, l)| (a.to_string(), b.to_string(), l)).collect();
        assert_eq!(got, want);
    }

    /// With tokens edited away in between, the node that held both ends is
    /// the highest of the nodes along the way.
    #[test]
    fn levels_up_spans_tokens_edited_away() {
        // `ex:o` to `ex:q`, `;` gone: up from `ex:o` to the predicate-object list.
        assert_eq!(levels_up(&[(0, 4), (4, 0)]), 4);
        // `ex:r` to `.`, `)` gone: up from `ex:r` (10) to the statement (2).
        assert_eq!(levels_up(&[(5, 0), (3, 0)]), 8);
        // `ex:p` to `;`, `ex:o` gone: the list, 4 levels above `ex:p`.
        assert_eq!(levels_up(&[(4, 0), (4, 4)]), 4);
        assert_eq!(levels_up(&[(3, 5)]), 3);
    }
}
