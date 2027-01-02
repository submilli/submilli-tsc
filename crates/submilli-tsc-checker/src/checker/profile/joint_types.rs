//! The type that a `const`'s own literal is held at by all that reads it
//! (PRF-365, D-1871): `const o = { limit: 5 }; f(o); f(o);`, of an `f` whose
//! parameter also has an optional `token`.
//!
//! TypeScript gives `o` the type of its literal, which says nothing of a
//! `token`, and rows `optional-member-width` (O-33), `writable-member-invariance`
//! (O-21) and `array-invariance` (O-20) relate a value of that type, held by
//! the `const` too, to no parameter that has one. But the program could have
//! declared `o` at a type that has it, and the rows would then take each call.
//! So where a site's value is, or holds, the name of such a `const`, this
//! module looks for the type it could have been declared with:
//!
//! 1. what each read of the name holds the value at (its **view**): the type
//!    of the parameter that a call passes it to, or of the variable declared
//!    with one, by itself or within literals written there; where such a
//!    literal is another `const`'s, what the reads of that one hold there; of
//!    any other read, the `const`'s own type;
//! 2. one type of the members of all of them, each of the type that the views
//!    which may write it give it ([`Checker::joint_of`]);
//! 3. whether that type serves ([`Checker::serves`]): the literal is related to
//!    it as at a declaration that writes it, and it to each view as a value that
//!    other places hold. A read of one member needs that member alone, and a
//!    write of one that it takes the values of the `const`'s own.
//!
//! The site is then related by that type in place of the `const`'s own. The
//! steps before the last choose a type and prove nothing: what is accepted is
//! what the rows accept of the program with the type written out, whatever
//! the order of its calls, its loops and its closures. Where two calls
//! disagree on a member no type serves, and each site keeps its error.
//!
//! A spread holds the members alone, in a copy. An object literal with one
//! lacks no optional member by row O-33 (I-797), for a member that the
//! `const`'s own type does not list is taken to be none. Once a call may add
//! one, the copy's place has to take it ([`View::Copied`]).
//!
//! A type that writes what the `const`'s own says is only read serves none: the
//! program that wrote `readonly` meant it ([`Checker::keeps_readonly`]). Nor does
//! one of which a view tells less than the pin's type: a member that a call adds
//! is listed wherever the value is seen ([`Checker::is_told_as`]).
//!
//! What it does not own: a value read once ([`super::read_once`]), which no
//! other place holds; one that a call makes, a `let`'s or a parameter's, whose
//! type stays the pin's.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use super::empty_arrays::{EmptyArrays, Onward, read_of_the_part};
use super::relations::{PairPlace, RunOf};
use super::written_values::{is_value, past_non_null, ways_out_past_casts};
use crate::prelude::*;

/// Most reads that the views of one `const` are of, and most members of the
/// views that are compared: past either, its type is the pin's.
pub(super) const STEPS: usize = 1024;

/// Most views of one `const` that differ and that its own type fails.
const VIEWS: usize = 32;

/// How deep the members of differing views are joined, and how many literals'
/// parts lead from a `const` to a place of its value.
pub(super) const DEPTH: usize = 8;

/// What the sites of a program asked.
#[derive(Default)]
pub(super) struct JointTypes {
    /// By variable: whether it is a `const` that holds its own literal.
    literals: FxHashMap<Node, bool>,
    /// By variable: its joint type; none where there is none.
    types: FxHashMap<Node, Option<TypeId>>,
    /// By variable: how each of its reads holds its value.
    reads: FxHashMap<Node, Option<Rc<[Read]>>>,
    /// By type: whether a part of it says that it is only read.
    readonly: FxHashMap<TypeId, bool>,
    /// By type: whether a part of it is any of several object types.
    choices: FxHashMap<TypeId, bool>,
    /// While a joint type is searched: the `const`s whose own it asked for, not
    /// told yet.
    wanted: Option<Vec<Node>>,
}

/// The joint type of a `const` that a search asks for is not told yet: the search
/// is made again when it is.
pub(super) struct NotTold;

/// A read of a `const`'s name.
struct Read {
    name: Node,
    held: Held,
}

/// Whether `parent` tests the value of its expression `at` alone: it sees nothing of
/// what the value holds.
fn is_tested_alone(ast: &Ast, parent: Node, at: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression => matches!(
            parent.operator_token(ast).kind(ast),
            SyntaxKind::InKeyword
                | SyntaxKind::EqualsEqualsToken
                | SyntaxKind::EqualsEqualsEqualsToken
                | SyntaxKind::ExclamationEqualsToken
                | SyntaxKind::ExclamationEqualsEqualsToken
        ),
        SyntaxKind::PrefixUnaryExpression => parent.operator(ast) == SyntaxKind::ExclamationToken,
        SyntaxKind::ConditionalExpression | SyntaxKind::ForStatement => parent.condition(ast) == at,
        SyntaxKind::IfStatement
        | SyntaxKind::WhileStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::ForInStatement => parent.expression(ast) == at,
        SyntaxKind::TypeOfExpression | SyntaxKind::VoidExpression | SyntaxKind::TemplateSpan => {
            true
        }
        _ => false,
    }
}

/// Whether `at` is the left of an `&&` whose own value is tested alone or dropped.
fn is_left_of_a_test(ast: &Ast, at: Node) -> bool {
    let is_logical = |node: Node, tokens: &[SyntaxKind]| {
        node.kind(ast) == SyntaxKind::BinaryExpression
            && tokens.contains(&node.operator_token(ast).kind(ast))
    };
    let mut value = at.parent(ast);
    if !is_logical(value, &[SyntaxKind::AmpersandAmpersandToken]) || value.left(ast) != at {
        return false;
    }
    for _ in 0..DEPTH {
        let parent = value.parent(ast);
        let passes = parent.kind(ast) == SyntaxKind::ParenthesizedExpression
            || is_logical(
                parent,
                &[SyntaxKind::AmpersandAmpersandToken, SyntaxKind::BarBarToken],
            );
        if !passes {
            return parent.kind(ast) == SyntaxKind::ExpressionStatement
                || is_tested_alone(ast, parent, value);
        }
        value = parent;
    }
    false
}

/// How a read of a `const` holds its value.
pub(super) enum Held {
    By(View),
    /// By another `const`.
    Kept(Kept),
}

/// How a `const` holds a value that a place of another's gives it.
#[derive(Clone)]
pub(super) struct Kept {
    /// The variable, or the name of a pattern.
    pub(super) variable: Node,
    /// The part of its value that is the value, or a copy of it.
    pub(super) path: Vec<Part>,
    /// The part of the value that it holds.
    pub(super) part: Vec<Part>,
    /// Where it holds a copy: the names whose members that has of its own.
    pub(super) over: Option<Rc<FxHashSet<Name>>>,
}

/// A part of a value: the member of a name, or any element.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Part {
    Member(Name),
    Element,
    /// What a `Map` has at the key of this literal type, or at any: on the way to an empty array
    /// alone ([`super::map_values`]).
    Value(Option<TypeId>),
}

/// What a place sees of a value that it holds, or holds a part of.
#[derive(Clone)]
pub(super) enum View {
    /// The value, at this type and no other: a call's parameter.
    Alone(TypeId),
    /// The value, at this type and no other, whose place writes none of it: a
    /// parameter that its function only reads (`only_read`).
    OnlyRead(TypeId),
    /// The value, at the `const`'s own type, and at this one where the read's
    /// place has one.
    Own(Option<TypeId>),
    /// The members, or the elements, in a literal that spreads the value: at
    /// this type and no other, where it is known, but the members of the names
    /// written after it.
    Copied(Option<TypeId>, Rc<FxHashSet<Name>>),
    /// This part, at the type that the `const`'s own gives it.
    Part(Part, Use),
    /// This part, written with a value that nothing else holds: what this
    /// expression makes.
    Written(Part, Node),
    /// This part, as this view says (`empty_arrays`).
    PartAs(Part, Rc<View>),
    /// That it is there, of the kind that the `const`'s own type says: a read that
    /// sees no more of it.
    There,
}

/// What a read of a `const`'s name does with a part of the value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Use {
    Read,
    /// It writes a value that is of the part's type there, and reads none.
    Write,
    Both,
}

/// The types at which views see one place of a value: those that may write it,
/// those that only read it, and those that only read it and all that is in it.
#[derive(Default)]
struct Slot {
    writable: Vec<TypeId>,
    readonly: Vec<TypeId>,
    only_read: Vec<TypeId>,
}

impl Slot {
    fn is_empty(&self) -> bool {
        self.writable.is_empty() && self.readonly.is_empty() && self.only_read.is_empty()
    }
}

/// The views that a `const`'s own type fails: of its value, of its value where
/// the place writes nothing in it ([`View::OnlyRead`]), and of its members alone.
#[derive(Default)]
struct Failed {
    whole: Vec<TypeId>,
    only_read: Vec<TypeId>,
    copied: Vec<(TypeId, Rc<FxHashSet<Name>>)>,
}

/// The part of a value that `element` of a pattern takes; none of a name that is
/// computed.
pub(super) fn part_of_an_element(ast: &Ast, element: Node) -> Option<Part> {
    if element.parent(ast).kind(ast) != SyntaxKind::ObjectBindingPattern {
        return Some(Part::Element);
    }
    let written = element.property_name(ast);
    let member = if written.is_some() {
        written
    } else {
        element.name(ast)
    };
    (member.kind(ast) == SyntaxKind::Identifier || is_string_literal_like(ast, member))
        .then(|| Part::Member(member.text_name(ast)))
}

impl Checker<'_> {
    /// The variable whose value the identifier `name` surely is, where it is a
    /// `const` of one literal, or of one on each way out (a conditional's), at
    /// a type that a cast names or at its own.
    fn literal_const(&mut self, name: Node) -> Option<Node> {
        let mut names = self.written_names();
        let symbol = self.sure_value(name, &mut names)?;
        let variable = self.sym(symbol).value_declaration;
        (variable.is_some() && self.holds_its_literal(variable)).then_some(variable)
    }

    /// Whether `variable` is a `const` as [`Checker::literal_const`] says.
    pub(super) fn holds_its_literal(&mut self, variable: Node) -> bool {
        let ast = self.ast;
        *self
            .strict_check
            .joint_types
            .literals
            .entry(variable)
            .or_insert_with(|| {
                if variable.kind(ast) != SyntaxKind::VariableDeclaration
                    || variable.name(ast).kind(ast) != SyntaxKind::Identifier
                    || !is_var_const(ast, variable)
                {
                    return false;
                }
                let mut ways = Vec::new();
                ways_out_past_casts(ast, variable.initializer(ast), &mut ways);
                !ways.is_empty()
                    && ways.iter().all(|way| {
                        matches!(
                            way.kind(ast),
                            SyntaxKind::ObjectLiteralExpression
                                | SyntaxKind::ArrayLiteralExpression
                        )
                    })
            })
    }

    /// Whether the identifier `name` may be of a `const` that has a joint type
    /// ([`Checker::joint_type`]).
    pub(super) fn may_have_a_joint_type(&mut self, name: Node) -> bool {
        self.literal_const(name).is_some()
    }

    /// The type that every read of the `const` that `name` names holds its
    /// literal at (the module documentation); none where no type serves them
    /// all. Asked where the files are checked. No search begins within another:
    /// one that needs the type of a `const` that has not been asked about ends
    /// ([`NotTold`]), and is made again once that one is told, so that neither
    /// the answer depends on what was asked before, nor the stack on how many
    /// `const`s name each other.
    pub(super) fn joint_type(&mut self, name: Node) -> Result<Option<TypeId>, NotTold> {
        if !self.strict_check.deciding {
            return Ok(None);
        }
        let Some(asked) = self.literal_const(name) else {
            return Ok(None);
        };
        let joint = &mut self.strict_check.joint_types;
        if let Some(&known) = joint.types.get(&asked) {
            return Ok(known);
        }
        if let Some(wanted) = &mut joint.wanted {
            wanted.push(asked);
            return Err(NotTold);
        }
        // (Those that are searched, each of which waits for the one after it.)
        let mut open: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![asked];
        let mut last = None;
        while let Some(&variable) = pending.last() {
            if self.strict_check.joint_types.types.contains_key(&variable) {
                pending.pop();
                continue;
            }
            open.insert(variable);
            self.strict_check.joint_types.wanted = Some(Vec::new());
            let site = self.enter_no_site();
            let found = self.find_joint_type(variable);
            self.leave_no_site(site);
            let mut wanted = self
                .strict_check
                .joint_types
                .wanted
                .take()
                .unwrap_or_default();
            // (One that waits for this one is read before it is made: an error
            // of TypeScript's.)
            wanted.retain(|inner| !open.contains(inner));
            if wanted.is_empty() {
                self.strict_check.joint_types.types.insert(variable, found);
                last = found;
                pending.pop();
            } else {
                pending.append(&mut wanted);
            }
        }
        // (The first of the list is told last.)
        Ok(last)
    }

    /// The types to ask of a value of the pin's type `own` that is held at each of
    /// `places`, not all of which `own` serves: the one that it does not, where that is
    /// one, then one of the members of each. A choice, which nothing proves.
    pub(super) fn types_for(&mut self, own: TypeId, places: &[TypeId]) -> Vec<TypeId> {
        let views: Vec<View> = places.iter().copied().map(View::Alone).collect();
        // (With no call that only reads there is one set of them.)
        let Some(failed) = self
            .failed_views(own, &views)
            .and_then(|mut failed| failed.pop())
            .and_then(|failed| self.of_objects(own, failed))
        else {
            return Vec::new();
        };
        let mut found = match failed.whole.as_slice() {
            &[only] => vec![only],
            _ => Vec::new(),
        };
        found.extend(self.joint_of(own, &failed, &mut { STEPS }, DEPTH));
        found.retain(|&joint| self.keeps_readonly(own, joint, &mut { STEPS }, DEPTH));
        found
    }

    /// See [`Checker::joint_type`].
    fn find_joint_type(&mut self, variable: Node) -> Option<TypeId> {
        let own = self.get_type_of_symbol(variable.symbol(self.ast));
        let views = self.views_of(variable)?;
        self.failed_views(own, &views)?
            .into_iter()
            .find_map(|failed| {
                let failed = self.of_objects(own, failed)?;
                let joint = self.joint_of(own, &failed, &mut { STEPS }, DEPTH)?;
                (self.keeps_readonly(own, joint, &mut { STEPS }, DEPTH)
                    && self.serves(joint, variable, own, &views))
                .then_some(joint)
            })
    }

    /// Those of `views` that `own`, the pin's type of a `const`, fails; none where
    /// there is none. First with each call that only reads as one that may write:
    /// the type that it asks for serves the others most often. Then, where there is
    /// such a call, with no more asked by it than that it reads.
    fn failed_views(&mut self, own: TypeId, views: &[View]) -> Option<Vec<Failed>> {
        let mut alike = Failed::default();
        let mut apart = Failed::default();
        let mut asked: FxHashSet<TypeId> = FxHashSet::default();
        let mut read: FxHashSet<TypeId> = FxHashSet::default();
        for view in views {
            let of_a_part = self.type_of_a_part_s_view(view);
            match of_a_part.as_ref().unwrap_or(view) {
                View::Alone(ty) | View::Own(Some(ty)) => {
                    if asked.insert(*ty) && !self.is_held_as(own, *ty) {
                        self.add_distinct(&mut alike.whole, *ty);
                        self.add_distinct(&mut apart.whole, *ty);
                    }
                }
                View::OnlyRead(ty) => {
                    if read.insert(*ty) && !self.is_held_as(own, *ty) {
                        self.add_distinct(&mut alike.whole, *ty);
                        if !self.is_only_read_as(own, *ty) {
                            self.add_distinct(&mut apart.only_read, *ty);
                        }
                    }
                }
                View::Copied(Some(ty), over) => {
                    let over = self.those_listed(*ty, over);
                    let is_known = |(known, names): &(TypeId, Rc<FxHashSet<Name>>)| {
                        known == ty && *names == over
                    };
                    if !apart.copied.iter().any(is_known) {
                        apart.copied.push((*ty, over));
                    }
                }
                _ => {}
            }
            if alike.whole.len().saturating_add(apart.copied.len()) > VIEWS {
                return None;
            }
        }
        if apart.whole.is_empty() && apart.only_read.is_empty() && apart.copied.is_empty() {
            return None;
        }
        alike.copied.clone_from(&apart.copied);
        if alike.whole.len() == apart.whole.len() {
            return Some(vec![alike]);
        }
        Some(vec![alike, apart])
    }

    /// Those of the names `over` that the type `ty` lists: two copies that differ in
    /// others ask it for the same.
    fn those_listed(&mut self, ty: TypeId, over: &Rc<FxHashSet<Name>>) -> Rc<FxHashSet<Name>> {
        let member = |name: &Name| Part::Member(name.clone());
        if over
            .iter()
            .all(|name| self.part_type(ty, &member(name)).is_some())
        {
            return Rc::clone(over);
        }
        let listed = over
            .iter()
            .filter(|&name| self.part_type(ty, &member(name)).is_some());
        Rc::new(listed.cloned().collect())
    }

    /// The views `failed` as object types; none where one is of several.
    fn of_objects(&mut self, own: TypeId, mut failed: Failed) -> Option<Failed> {
        let is_alone = failed.whole.len().saturating_add(failed.only_read.len()) == 1
            && failed.copied.is_empty();
        for view in failed.whole.iter_mut().chain(&mut failed.only_read) {
            *view = match self.object_part(*view, own) {
                Some(part) => part,
                // (Of a view that is any of several objects, itself.)
                None if is_alone => self.get_non_nullable_type(*view),
                None => return None,
            };
        }
        Some(failed)
    }

    /// How each place that holds the value of the `const` `variable`, or a part
    /// of it, sees it; none where one is not told, or where they are of more
    /// than [`STEPS`] reads.
    fn views_of(&mut self, variable: Node) -> Option<Vec<View>> {
        let ast = self.ast;
        let scope = get_enclosing_block_scope_container(ast, variable);
        let mut steps = STEPS;
        let mut views = Vec::new();
        let mut met: FxHashSet<(Node, Vec<Part>)> = FxHashSet::default();
        let mut pending = vec![Kept {
            variable,
            path: Vec::new(),
            part: Vec::new(),
            over: None,
        }];
        while let Some(kept) = pending.pop() {
            // (One that holds a part or a copy is of few reads, `steps`.)
            let is_whole = kept.part.is_empty() && kept.over.is_none();
            if is_whole && !met.insert((kept.variable, kept.path.clone())) {
                continue;
            }
            // (Another module reads it at its own type.)
            if get_combined_modifier_flags(ast, kept.variable).intersects(ModifierFlags::EXPORT) {
                views.push(View::Own(None));
            }
            for read in self.reads_of(kept.variable)?.iter() {
                steps = steps.checked_sub(1)?;
                let view = match &read.held {
                    Held::By(view) => {
                        let view = self.view_of_a_part(view, &kept.path);
                        view.and_then(|view| self.view_of_the_kept(&kept, view))
                    }
                    Held::Kept(next) => match kept.kept_by(next) {
                        Onward::Kept(next) => {
                            let read = read_of_the_part(&next.part);
                            pending.push(next);
                            read
                        }
                        Onward::Untold => Some(View::Own(None)),
                        Onward::Apart => None,
                    },
                };
                let Some(view) = view else {
                    continue;
                };
                if let Some(ty) = view.place()
                    && self.is_of_a_scope_within(ty, read.name, scope)
                {
                    return None;
                }
                views.push(view);
            }
        }
        Some(views)
    }

    /// How `view`, of a value, sees the part `path` of it; none where it holds
    /// nothing of that.
    fn view_of_a_part(&mut self, view: &View, path: &[Part]) -> Option<View> {
        let Some(first) = path.first() else {
            return Some(view.clone());
        };
        let part = match view {
            // (It asks nothing of a part.)
            View::There => return None,
            View::OnlyRead(ty) => {
                let part = self.type_of_the_part(*ty, path);
                return Some(part.map_or(View::Own(None), View::OnlyRead));
            }
            View::Alone(ty) => self.type_of_the_part(*ty, path),
            View::Own(_) => None,
            View::Copied(ty, over) => {
                if matches!(first, Part::Member(name) if over.contains(name)) {
                    return None;
                }
                ty.and_then(|ty| self.type_of_the_part(ty, path))
            }
            // (Another member than this one.)
            View::Part(part @ Part::Member(_), _) | View::Written(part @ Part::Member(_), _)
                if part != first && matches!(first, Part::Member(_)) =>
            {
                return None;
            }
            View::PartAs(Part::Member(name), _) if matches!(first, Part::Member(other) if other != name) =>
            {
                return None;
            }
            View::PartAs(part, view) if part == first => {
                return self.view_of_a_part(view, path.get(1..).unwrap_or_default());
            }
            View::Part(..) | View::Written(..) | View::PartAs(..) => None,
        };
        Some(part.map_or(View::Own(None), View::Alone))
    }

    /// The type at which a place of the type `ty` holds the part `path` of its
    /// value, where each value on the way is of one object type.
    pub(super) fn type_of_the_part(&mut self, ty: TypeId, path: &[Part]) -> Option<TypeId> {
        path.iter().try_fold(ty, |ty, part| {
            let object = self.only_object(ty)?;
            // (Which of a tuple's elements it is, the path does not say.)
            if self.is_tuple_type(object) && *part == Part::Element {
                return None;
            }
            self.part_type(object, part)
        })
    }

    /// How each read of the `const` `variable` holds its value, found once;
    /// none where one is not told.
    fn reads_of(&mut self, variable: Node) -> Option<Rc<[Read]>> {
        if let Some(known) = self.strict_check.joint_types.reads.get(&variable) {
            return known.clone();
        }
        let found = self.find_reads(variable).map(Rc::from);
        self.strict_check
            .joint_types
            .reads
            .insert(variable, found.clone());
        found
    }

    /// See [`Checker::reads_of`].
    fn find_reads(&mut self, variable: Node) -> Option<Vec<Read>> {
        let ast = self.ast;
        let scope = get_enclosing_block_scope_container(ast, variable);
        // (The names of a file that is no module are every file's.)
        if scope.kind(ast) == SyntaxKind::SourceFile && !is_external_module(ast, scope) {
            return None;
        }
        let declared = self.get_symbol_of_declaration(variable);
        let own = self.get_type_of_symbol(declared);
        let named = self.named_within(scope, &variable.name(ast).text_name(ast));
        if named.len() > STEPS {
            return None;
        }
        let mut names = self.written_names();
        let mut reads = Vec::with_capacity(named.len());
        for name in named {
            if name == variable.name(ast) {
                continue;
            }
            // (Of an export, another module reads it at its own type, and what a
            // type's `typeof o` types is taken to list all that it has.)
            if name.parent(ast).kind(ast) == SyntaxKind::ExportSpecifier
                || is_in_type_query(ast, name)
            {
                let held = Held::By(View::Own(None));
                reads.push(Read { name, held });
                continue;
            }
            // (A label holds no value.)
            if !is_value(ast, name) {
                continue;
            }
            // (Another variable of the name, in a scope within.)
            if self.sure_value(name, &mut names)? != declared {
                continue;
            }
            // (A test narrowed it: its places are of another type.)
            if self.type_of_value(name) != own {
                return None;
            }
            match self.taken_apart(name, own) {
                Some(parts) => reads.extend(parts.into_iter().map(|held| Read { name, held })),
                None => {
                    let held = self.held_by(name);
                    reads.push(Read { name, held });
                }
            }
        }
        Some(reads)
    }

    /// The parts that a declaration's pattern reads of the `const` that `name`
    /// names, of the type `own`: `const { limit } = o`. None where `name` is no
    /// pattern's value, where the pattern has a rest or a name that is computed,
    /// or where it reads several members of a value of several object types: a
    /// test of one of its names then narrows the others.
    fn taken_apart(&mut self, name: Node, own: TypeId) -> Option<Vec<Held>> {
        let ast = self.ast;
        let mut declaration = name.parent(ast);
        while matches!(
            declaration.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            declaration = declaration.parent(ast);
        }
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || past_non_null(ast, declaration.initializer(ast)) != name
            || declaration.type_(ast).is_some()
        {
            return None;
        }
        let pattern = declaration.name(ast);
        let by_name = pattern.kind(ast) == SyntaxKind::ObjectBindingPattern;
        if !by_name
            && !(pattern.kind(ast) == SyntaxKind::ArrayBindingPattern && self.is_array_type(own))
        {
            return None;
        }
        let mut views = Vec::new();
        if pattern.elements(ast).len() > 1 && self.only_object(own).is_none() {
            return None;
        }
        for element in pattern.elements(ast) {
            if element.kind(ast) != SyntaxKind::BindingElement || element.name(ast).is_nil() {
                continue;
            }
            if element.dot_dot_dot_token(ast).is_some() {
                return None;
            }
            let part = part_of_an_element(ast, element)?;
            views.push(match self.kept_by_an_element(element, &part) {
                Some(kept) => Held::Kept(kept),
                None => Held::By(View::Part(part, Use::Read)),
            });
        }
        Some(views)
    }

    /// Whether the type `ty` of the place of `read` may name a type parameter of
    /// a function or a class within `scope`, which is another type each time
    /// that runs.
    fn is_of_a_scope_within(&mut self, ty: TypeId, read: Node, scope: Node) -> bool {
        let ast = self.ast;
        let mut around = read.parent(ast);
        while around.is_some() && around != scope {
            // (An arrow has those of its context's signature, a class its `this`.)
            let generic = is_class_like(ast, around)
                || is_function_like(ast, around) && {
                    let signature = self.get_signature_from_declaration(around);
                    !self.sig(signature).type_parameters.is_empty()
                };
            if generic && self.could_contain_type_variables(ty) {
                return true;
            }
            around = around.parent(ast);
        }
        false
    }

    /// How the place of the expression `value` holds it.
    fn held_by(&mut self, value: Node) -> Held {
        self.held_within(value, DEPTH)
    }

    /// [`Checker::held_by`], of a value of which at most `accesses` reads of a part
    /// are followed.
    pub(super) fn held_within(&mut self, value: Node, accesses: usize) -> Held {
        let ast = self.ast;
        let mut at = value;
        let mut path = Vec::new();
        let mut literals = Vec::new();
        loop {
            // (A part so deep is taken to be read at the `const`'s own type.)
            if path.len() > DEPTH {
                return Held::By(View::Own(None));
            }
            let parent = at.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if past_non_null(ast, at) == value && parent.expression(ast) == at =>
                {
                    if self.is_a_removal(parent, at) {
                        return Held::By(View::There);
                    }
                    let view = self.part_read(parent);
                    return self.held_past_an_access(parent, view, accesses);
                }
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {}
                SyntaxKind::ConditionalExpression if parent.condition(ast) != at => {}
                SyntaxKind::BinaryExpression
                    if match parent.operator_token(ast).kind(ast) {
                        SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => true,
                        SyntaxKind::CommaToken | SyntaxKind::AmpersandAmpersandToken => {
                            parent.right(ast) == at
                        }
                        _ => false,
                    } => {}
                _ if is_tested_alone(ast, parent, at) || is_left_of_a_test(ast, at) => {
                    return Held::By(View::Alone(self.unknown_type));
                }
                SyntaxKind::PropertyAssignment if parent.initializer(ast) == at => {
                    match self.name_it_writes(parent) {
                        Some(name) => path.push(Part::Member(name)),
                        None => return Held::By(View::Own(None)),
                    }
                }
                SyntaxKind::ShorthandPropertyAssignment => {
                    path.push(Part::Member(parent.name(ast).text_name(ast)));
                }
                SyntaxKind::ObjectLiteralExpression => literals.push(parent),
                SyntaxKind::ArrayLiteralExpression => {
                    path.push(Part::Element);
                    literals.push(parent);
                }
                SyntaxKind::SpreadAssignment if path.is_empty() => {
                    return self.copied_by(parent);
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    // (A call that was not resolved has an error of its own.)
                    if parent.expression(ast) == at || self.resolved_call(parent).is_none() {
                        return Held::By(View::Own(None));
                    }
                    if literals.is_empty() && self.takes_any_object(parent, at) {
                        return Held::By(View::Alone(self.unknown_type));
                    }
                    let place = self.place_type(value);
                    // (An `unknown` place gives no type to a part of a literal given to it.)
                    let around = literals
                        .last()
                        .and_then(|&literal| self.place_type(literal));
                    if around.is_some_and(|ty| self.ty(ty).flags.intersects(TypeFlags::UNKNOWN)) {
                        return Held::By(View::Alone(self.unknown_type));
                    }
                    return Held::By(match place {
                        Some(ty) if self.have_one_place_each(&literals) => {
                            if self.is_given_to_be_read(parent, at) {
                                View::OnlyRead(ty)
                            } else {
                                View::Alone(ty)
                            }
                        }
                        _ => View::Own(place),
                    });
                }
                SyntaxKind::VariableDeclaration if parent.initializer(ast) == at => {
                    if parent.type_(ast).is_nil()
                        && (self.holds_its_literal(parent)
                            || path.is_empty() && self.names_an_empty_array(value, parent))
                    {
                        path.reverse();
                        return Held::Kept(Kept {
                            variable: parent,
                            path,
                            part: Vec::new(),
                            over: None,
                        });
                    }
                    let place = self.place_type(value);
                    // (An `unknown` variable has the value's own type.)
                    return Held::By(match place {
                        Some(ty)
                            if parent.type_(ast).is_some()
                                && !self.ty(ty).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
                                && self.have_one_place_each(&literals) =>
                        {
                            View::Alone(ty)
                        }
                        _ => View::Own(place),
                    });
                }
                SyntaxKind::SpreadElement
                    if path.is_empty()
                        && parent.parent(ast).kind(ast) == SyntaxKind::ArrayLiteralExpression =>
                {
                    return self.copied_into(parent.parent(ast), Rc::default());
                }
                SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                    return Held::By(View::Own(None));
                }
                // (A value that goes on by another: an alias, a store, a
                // `return`.)
                _ => {
                    let place = self.place_type(value);
                    let only = place.and_then(|ty| self.only_place_after(value, at, ty));
                    return Held::By(match only {
                        Some(ty) if self.have_one_place_each(&literals) => View::Alone(ty),
                        _ => View::Own(place),
                    });
                }
            }
            at = parent;
        }
    }

    /// How the literal that `spread` is of, which has a copy of the members of
    /// `value`, holds those.
    fn copied_by(&mut self, spread: Node) -> Held {
        let ast = self.ast;
        let literal = spread.parent(ast);
        let later = literal
            .properties(ast)
            .iter()
            .filter(|property| property.pos(ast) > spread.pos(ast));
        let mut over: FxHashSet<Name> = FxHashSet::default();
        for property in later.take(STEPS) {
            if property.kind(ast) == SyntaxKind::SpreadAssignment {
                let ty = self.type_of_value(property.expression(ast));
                over.extend(self.surely_spread(ty));
            }
            // (Of one that is not listed, the copy is taken to have the member.)
            over.extend(self.name_it_writes(property));
        }
        self.copied_into(literal, Rc::new(over))
    }

    /// The names of the members that a spread of a value of the object type `ty`
    /// always writes; none where they are more than [`STEPS`].
    pub(super) fn surely_spread(&mut self, ty: TypeId) -> Vec<Name> {
        if !self.ty(ty).flags.intersects(TypeFlags::OBJECT) {
            return Vec::new();
        }
        let properties = self.get_properties_of_type(ty);
        if properties.len() > STEPS {
            return Vec::new();
        }
        properties
            .into_iter()
            .filter(|&property| {
                self.is_spreadable_property(property)
                    && !self.sym(property).flags.intersects(SymbolFlags::OPTIONAL)
            })
            .map(|property| self.sym(property).name.clone())
            .collect()
    }

    /// How `literal` holds the members, or the elements, of a value that it
    /// spreads: at the object type of its place, where it is held at no other type.
    fn copied_into(&mut self, literal: Node, over: Rc<FxHashSet<Name>>) -> Held {
        let place = match self.held_by(literal) {
            Held::By(View::Alone(ty) | View::OnlyRead(ty)) => self.only_object(ty),
            Held::Kept(kept) => return Held::Kept(kept.of_a_copy(over)),
            _ => None,
        };
        Held::By(View::Copied(place, over))
    }

    /// The type that the place of the expression `node` gives it.
    fn place_type(&mut self, node: Node) -> Option<TypeId> {
        Some(self.get_contextual_type(node, ContextFlags::NONE)).filter(|ty| ty.is_some())
    }

    /// Whether the place of each of `literals`, those around a value, is of one
    /// object type, so that the types its parts are held at are those of that
    /// type's.
    fn have_one_place_each(&mut self, literals: &[Node]) -> bool {
        literals.iter().all(|&literal| {
            self.place_type(literal)
                .is_some_and(|ty| self.only_object(ty).is_some())
        })
    }

    /// The object type that a value of `ty` is of where it is no primitive.
    pub(super) fn only_object(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut members = self.union_members(ty);
        members.retain(|&member| !self.ty(member).flags.intersects(TypeFlags::PRIMITIVE));
        match members.as_slice() {
            [only]
                if self
                    .ty(*only)
                    .flags
                    .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION) =>
            {
                Some(*only)
            }
            _ => None,
        }
    }

    /// The view that the access `access` of a `const`'s name has of it.
    pub(super) fn part_read(&mut self, access: Node) -> View {
        let ast = self.ast;
        if is_delete_target(ast, access) {
            return View::Own(None);
        }
        let used = if get_assignment_target_kind(ast, access) == AssignmentKind::NONE {
            Use::Read
        } else {
            let assignment = access.parent(ast);
            let alone = assignment.kind(ast) == SyntaxKind::BinaryExpression
                && assignment.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken;
            if alone { Use::Write } else { Use::Both }
        };
        if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
            return View::Part(Part::Member(access.name(ast).text_name(ast)), used);
        }
        let key = self.type_of_value(access.argument_expression(ast));
        if self.ty(key).flags.intersects(TypeFlags::NUMBER_LITERAL) {
            let object = self.type_of_value(access.expression(ast));
            let object = self.only_object(object);
            // (`t[0]` of a tuple is that element, not any.)
            if object.is_some_and(|object| self.is_array_type(object)) {
                return View::Part(Part::Element, used);
            }
        }
        if self.is_type_usable_as_property_name(key) {
            return View::Part(
                Part::Member(self.get_property_name_from_type_as_name(key)),
                used,
            );
        }
        if self.ty(key).flags.intersects(TypeFlags::NUMBER) {
            return View::Part(Part::Element, used);
        }
        View::Own(None)
    }

    /// Whether `call` is of a method of the library's whose parameter for
    /// `argument` is declared as any object (`Object.keys`): it gives the value no
    /// type. One of a type parameter, which such a type stands for in this call
    /// (`push` of an `object[]`, `Object.assign`), may keep the value or return it.
    fn takes_any_object(&mut self, call: Node, argument: Node) -> bool {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        let Some(index) = arguments.iter().position(|given| given == argument) else {
            return false;
        };
        let spread = arguments
            .iter()
            .take(index)
            .any(|given| given.kind(ast) == SyntaxKind::SpreadElement);
        if spread || !self.calls_the_library(call) {
            return false;
        }
        let (Some(mut signature), Ok(position)) = (self.resolved_call(call), i32::try_from(index))
        else {
            return false;
        };
        while self.sig(signature).target.is_some() {
            signature = self.sig(signature).target;
        }
        let declared = self.try_get_type_at_position(signature, position);
        declared.is_some() && self.tells_nothing(declared)
    }

    /// Whether `ty` is a type of any object, which lists no member.
    fn tells_nothing(&mut self, ty: TypeId) -> bool {
        self.ty(ty).flags.intersects(TypeFlags::NON_PRIMITIVE)
            || self.ty(ty).flags.intersects(TypeFlags::OBJECT) && self.is_empty_object_type(ty)
    }

    /// The type of the part `part` of a value of `ty`, where it has one: of a
    /// member that it does not list, its index signature's.
    pub(super) fn part_type(&mut self, ty: TypeId, part: &Part) -> Option<TypeId> {
        let found = match part {
            Part::Member(name) => {
                let property = self.get_property_of_type(ty, name);
                if property.is_nil() {
                    let info =
                        self.get_applicable_index_info_for_name(ty, self.ast.names.text(name));
                    return info.is_some().then(|| self.index_info(info).value_type);
                }
                self.get_type_of_symbol(property)
            }
            Part::Element => {
                let number = self.number_type;
                self.get_index_type_of_type(ty, number)
            }
            Part::Value(_) => return self.value_of_a_map(ty),
        };
        Some(found).filter(|found| found.is_some())
    }

    /// [`Checker::part_type`] of a value of `ty` that is of any of several objects, where each has
    /// the part: of all their types.
    pub(super) fn part_type_of_each(&mut self, ty: TypeId, part: &Part) -> Option<TypeId> {
        let ty = self.get_non_nullable_type(ty);
        let mut found = Vec::new();
        for member in self.union_members(ty) {
            let object = self.get_apparent_type(member);
            found.push(self.part_type(object, part)?);
        }
        (!found.is_empty()).then(|| self.get_union_type(&found))
    }

    /// Whether the argument `argument` of `call` is given to a parameter that its
    /// function only reads.
    fn is_given_to_be_read(&mut self, call: Node, argument: Node) -> bool {
        let arguments = call.arguments(self.ast);
        let before = arguments.iter().take_while(|&each| each != argument);
        let is_spread = before
            .clone()
            .any(|each| each.kind(self.ast) == SyntaxKind::SpreadElement);
        let Ok(position) = i32::try_from(before.count()) else {
            return false;
        };
        !is_spread
            && matches!(
                self.run_of_argument(call, PairPlace::Argument(position)),
                Ok(RunOf::OnlyRead)
            )
    }

    /// Whether the rows relate a value of the type `source`, which other places
    /// hold too, to `target`.
    pub(super) fn is_held_as(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_held_for(source, target, RunOf::Plain)
    }

    /// The same of a place that writes none of it ([`View::OnlyRead`]).
    pub(super) fn is_only_read_as(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_held_for(source, target, RunOf::OnlyRead)
    }

    fn is_held_for(&mut self, source: TypeId, target: TypeId, of: RunOf) -> bool {
        source == target || {
            let saved = self.enter_value_hold(true, false, false);
            let related = self.is_related_for(source, target, of);
            self.leave_value_hold(saved);
            related
        }
    }

    pub(super) fn is_strictly_related(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_related_for(source, target, RunOf::Plain)
    }

    fn is_related_for(&mut self, source: TypeId, target: TypeId, of: RunOf) -> bool {
        let check = &mut self.strict_check;
        // (A literal's own arrays are marked, `fresh_values`.)
        let saved = std::mem::replace(&mut check.empty_arrays, EmptyArrays::Elsewhere);
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            of,
            None,
            None,
            None,
        );
        self.strict_check.empty_arrays = saved;
        run.related
    }

    /// Whether `joint` writes nothing that `own`, the pin's type of the same
    /// value, says is only read, at any depth of its members: a program that
    /// writes `readonly` means it (row `readonly-member-view`).
    fn keeps_readonly(
        &mut self,
        own: TypeId,
        joint: TypeId,
        steps: &mut usize,
        depth: usize,
    ) -> bool {
        if own == joint {
            return true;
        }
        let Some((depth, left)) = depth.checked_sub(1).zip(steps.checked_sub(1)) else {
            return !self.says_readonly(own);
        };
        *steps = left;
        let place = self.only_object(joint);
        for member in self.union_members(own) {
            // (Of types of other shapes, the pin's alone tells what it reads.)
            let compared = place.filter(|&place| {
                self.has_members_alone(member)
                    && self.has_members_alone(place)
                    && self.ty(member).flags.intersects(TypeFlags::OBJECT)
            });
            let Some(place) = compared else {
                if self.says_readonly(member) {
                    return false;
                }
                continue;
            };
            for property in self.get_properties_of_type(member) {
                let name = self.sym(property).name.clone();
                let held = self.get_property_of_type(place, &name);
                if held.is_nil() {
                    continue;
                }
                if self.is_said_readonly(property) && !self.is_readonly_symbol(held) {
                    return false;
                }
                let (own, joint) = (
                    self.get_type_of_symbol(property),
                    self.get_type_of_symbol(held),
                );
                if !self.keeps_readonly(own, joint, steps, depth) {
                    return false;
                }
            }
        }
        true
    }

    /// Whether the program writes `readonly` for the member `property`, where a
    /// literal's `as const` is no type's word for it.
    pub(super) fn is_said_readonly(&mut self, property: SymbolId) -> bool {
        self.is_readonly_symbol(property) && !self.is_readonly_by_assertion(property)
    }

    /// Whether `ty`, or a part of it at any depth, says that it is only read.
    fn says_readonly(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.strict_check.joint_types.readonly.get(&ty) {
            return known;
        }
        let found = self.has_a_part(ty, |c, part| {
            if c.is_array_or_tuple_type(part) {
                return !c.is_mutable_array_or_tuple(part);
            }
            c.get_index_infos_of_type(part)
                .iter()
                .any(|&info| c.index_info(info).is_readonly)
                || c.get_properties_of_type(part)
                    .into_iter()
                    .any(|property| c.is_said_readonly(property))
        });
        self.strict_check.joint_types.readonly.insert(ty, found);
        found
    }

    /// Whether `ty`, or a part of it at any depth, is any of several object
    /// types.
    fn is_a_choice(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.strict_check.joint_types.choices.get(&ty) {
            return known;
        }
        let found = self.has_a_part(ty, |c, part| c.objects_of(part).len() > 1);
        self.strict_check.joint_types.choices.insert(ty, found);
        found
    }

    /// Whether `is` holds of `ty`, of a member of it where it is a union, or of
    /// a part of any at any depth; taken to be so of a type of more than
    /// [`STEPS`] parts.
    pub(super) fn has_a_part(
        &mut self,
        ty: TypeId,
        mut is: impl FnMut(&mut Self, TypeId) -> bool,
    ) -> bool {
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if self.objects_of(ty).is_empty() || !met.insert(ty) {
                continue;
            }
            if met.len() > STEPS || is(self, ty) {
                return true;
            }
            if self.ty(ty).flags.intersects(TypeFlags::UNION) {
                pending.extend(self.objects_of(ty));
                continue;
            }
            if self.is_array_or_tuple_type(ty) {
                pending.extend(self.get_type_arguments(ty).iter());
                continue;
            }
            for &info in self.get_index_infos_of_type(ty).iter() {
                pending.push(self.index_info(info).value_type);
            }
            for property in self.get_properties_of_type(ty) {
                pending.push(self.get_type_of_symbol(property));
            }
        }
        false
    }

    /// The members of `ty`, or `ty`, that are objects.
    pub(super) fn objects_of(&mut self, ty: TypeId) -> Vec<TypeId> {
        let mut members = self.union_members(ty);
        members.retain(|&member| {
            self.ty(member)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
        });
        members
    }

    /// Whether a place of the type `target` may hold a value of `source`, which
    /// other places hold, as the rows have it, where the pin gives the value the
    /// type `own`, and tells no less of it than `own` does
    /// ([`Checker::is_told_as`]).
    pub(super) fn is_seen_as(&mut self, source: TypeId, own: TypeId, target: TypeId) -> bool {
        self.is_seen_for(source, own, target, RunOf::Plain)
    }

    /// The same of a place whose relation runs as `of` says.
    fn is_seen_for(&mut self, source: TypeId, own: TypeId, target: TypeId, of: RunOf) -> bool {
        self.is_held_for(source, target, of)
            && self.is_told_as(source, own, (target, of), (&mut { STEPS }, DEPTH))
    }

    /// Whether `target`, a type that `source` is related to, tells of a value of
    /// it what the rows are not asked of, at any depth:
    ///
    /// - each member of `source` that `own`, the pin's type of the value, does
    ///   not list. The value may have such a member once a place may write it,
    ///   and a spread of what `target` types is a literal that is taken to have
    ///   no member but those listed (I-797);
    /// - the one member of each union of objects that the value is of. TypeScript
    ///   relates `{ b?: number }` to `{ b?: undefined } | { b: number }` by the
    ///   values that `b` may have (`typeRelatedToDiscriminatedType`): a test that
    ///   tells the member there does not hold after a write through the other type.
    fn is_told_as(
        &mut self,
        source: TypeId,
        own: TypeId,
        (target, of): (TypeId, RunOf),
        (steps, depth): (&mut usize, usize),
    ) -> bool {
        if source == target
            || self.ty(target).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
            || source == own && !self.is_a_choice(target)
        {
            return true;
        }
        let objects = self.objects_of(source);
        if objects.is_empty() {
            return true;
        }
        let Some((depth, left)) = depth.checked_sub(1).zip(steps.checked_sub(1)) else {
            return false;
        };
        *steps = left;
        let places = self.objects_of(target);
        objects.into_iter().all(|object| {
            places.iter().any(|&place| {
                (places.len() == 1 || self.is_held_for(object, place, of))
                    && self.has_its_parts_told_as(object, own, (place, of), (&mut *steps, depth))
            })
        })
    }

    /// See [`Checker::is_told_as`], of the parts of the object type `source`.
    fn has_its_parts_told_as(
        &mut self,
        source: TypeId,
        own: TypeId,
        (target, of): (TypeId, RunOf),
        (steps, depth): (&mut usize, usize),
    ) -> bool {
        let mut parts = Vec::new();
        for info in self.get_index_infos_of_type(source).iter().copied() {
            let key = self.index_info(info).key_type;
            if self.get_index_type_of_type(target, key).is_nil()
                && self.get_index_type_of_type(own, key).is_nil()
            {
                return false;
            }
        }
        if self.is_array_type(source) || !self.get_index_infos_of_type(source).is_empty() {
            parts.push(Part::Element);
        }
        if !self.is_array_type(source) {
            for property in self.get_properties_of_type(source) {
                parts.push(Part::Member(self.sym(property).name.clone()));
            }
        }
        parts.into_iter().all(|part| {
            let Some(held) = self.part_type(source, &part) else {
                return true;
            };
            let own = self.part_type(own, &part);
            match self.part_type(target, &part) {
                Some(seen) => {
                    self.is_told_as(held, own.unwrap_or(seen), (seen, of), (&mut *steps, depth))
                }
                None => own.is_some(),
            }
        })
    }

    /// Whether `joint` serves as the type of `variable`, a `const` of the pin's
    /// type `own` that its places see as `views` say.
    fn serves(&mut self, joint: TypeId, variable: Node, own: TypeId, views: &[View]) -> bool {
        let mut parts: FxHashSet<(&Part, Use)> = FxHashSet::default();
        let mut asked: FxHashSet<TypeId> = FxHashSet::default();
        let mut read: FxHashSet<TypeId> = FxHashSet::default();
        for view in views {
            let is_known = match view {
                View::Alone(ty) => !asked.insert(*ty),
                View::OnlyRead(ty) => !read.insert(*ty),
                View::Part(part, used) => !parts.insert((part, *used)),
                View::Own(_)
                | View::Copied(..)
                | View::Written(..)
                | View::PartAs(..)
                | View::There => false,
            };
            if !is_known && !self.serves_a_view((joint, own), view) {
                return false;
            }
        }
        // (As the initializer of a variable declared with the type.)
        self.literal_as_named(variable.initializer(self.ast))
            .into_iter()
            .any(|made| self.is_strictly_related(made, joint))
    }

    /// Whether `joint`, for a value of the pin's type `own`, is what `view` sees.
    fn serves_a_view(&mut self, (joint, own): (TypeId, TypeId), view: &View) -> bool {
        match view {
            View::Alone(ty) => self.is_seen_as(joint, own, *ty),
            View::OnlyRead(ty) => self.is_seen_for(joint, own, *ty, RunOf::OnlyRead),
            View::Own(place) => [Some(own), *place]
                .into_iter()
                .flatten()
                .all(|ty| self.is_seen_as(joint, own, ty)),
            View::Copied(place, over) => self.serves_a_copy((joint, own), *place, over),
            View::Part(part, used) => self
                .part_type(joint, part)
                .zip(self.part_type(own, part))
                .is_some_and(|(held, seen)| {
                    (*used == Use::Write || self.is_seen_as(held, seen, seen))
                        && (*used == Use::Read || self.is_seen_as(seen, seen, held))
                }),
            View::Written(part, value) => self.part_type(joint, part).is_some_and(|held| {
                self.literal_as_named(*value)
                    .into_iter()
                    .any(|made| self.is_strictly_related(made, held))
            }),
            View::There => self.is_there_as(joint, own),
            View::PartAs(part, view) => self
                .part_type(joint, part)
                .zip(self.part_type(own, part))
                .is_some_and(|parts| self.serves_a_view(parts, view)),
        }
    }

    /// Whether the elements or the members of `joint`, for a value of the pin's type
    /// `own`, are what a copy of them at the place `place` may have, but those of
    /// the names `over`. Where the place is not known, the copy is of the members
    /// that `own` lists, each of its type there, and has no other. An index signature
    /// of `joint` is of each member that `own` or the place lists, as a view may have
    /// written it, and of what the place's signature takes (I-3539).
    fn serves_a_copy(
        &mut self,
        (joint, own): (TypeId, TypeId),
        place: Option<TypeId>,
        over: &FxHashSet<Name>,
    ) -> bool {
        if self.is_array_type(joint) {
            return self.serves_a_copied_part((joint, own), place, &Part::Element);
        }
        for info in self.get_index_infos_of_type(joint).iter().copied() {
            let (key, held) = (
                self.index_info(info).key_type,
                self.index_info(info).value_type,
            );
            let seen = place.map(|place| self.get_index_type_of_type(place, key));
            if let Some(seen) = seen.filter(|seen| seen.is_some())
                && !self.is_seen_as(held, seen, seen)
            {
                return false;
            }
        }
        let mut names: FxHashSet<Name> = FxHashSet::default();
        for ty in [Some(joint), Some(own), place].into_iter().flatten() {
            for property in self.get_properties_of_type(ty) {
                names.insert(self.sym(property).name.clone());
            }
        }
        names.retain(|name| !over.contains(name));
        names
            .into_iter()
            .all(|name| self.serves_a_copied_part((joint, own), place, &Part::Member(name)))
    }

    /// [`Checker::serves_a_copy`] of the part `part`, which one of the types lists.
    fn serves_a_copied_part(
        &mut self,
        (joint, own): (TypeId, TypeId),
        place: Option<TypeId>,
        part: &Part,
    ) -> bool {
        let listed = self.part_type(own, part);
        let seen = place.and_then(|place| self.part_type(place, part));
        let Some(held) = self.part_type(joint, part) else {
            // (A place that lists one that the value has not takes it for none only
            // where it is optional, as of any literal, I-797.)
            return match (place, seen) {
                (Some(_), None) => true,
                (Some(place), Some(_)) => listed.is_none() && self.is_optional_part(place, part),
                (None, _) => listed.is_none(),
            };
        };
        match (seen, listed) {
            (Some(seen), _) => self.is_seen_as(held, listed.unwrap_or(seen), seen),
            // (No one reads a member that the place does not list. One that `own`
            // does not list either is told to no one.)
            (None, Some(listed)) => place.is_some() || self.is_seen_as(held, listed, listed),
            (None, None) => false,
        }
    }

    /// Whether the member `part` of `ty` is one that a value may lack.
    fn is_optional_part(&mut self, ty: TypeId, part: &Part) -> bool {
        let Part::Member(name) = part else {
            return false;
        };
        let property = self.get_property_of_type(ty, name);
        property.is_some() && self.sym(property).flags.intersects(SymbolFlags::OPTIONAL)
    }

    /// Adds `ty` to `types` where none is identical to it.
    fn add_distinct(&mut self, types: &mut Vec<TypeId>, ty: TypeId) {
        if !types
            .iter()
            .any(|&known| known == ty || self.is_type_identical_to(known, ty))
        {
            types.push(ty);
        }
    }

    /// The one member of `view` that is no primitive, and that a value of the
    /// type `own` is of.
    fn object_part(&mut self, view: TypeId, own: TypeId) -> Option<TypeId> {
        let mut members = self.union_members(view);
        members.retain(|&member| !self.ty(member).flags.intersects(TypeFlags::PRIMITIVE));
        if members.len() > 1 {
            members.retain(|&member| self.is_type_assignable_to(own, member));
        }
        match members.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// A type of the members of `own` and of each of the views `failed`: a
    /// choice, which [`Checker::serves`] is asked of.
    fn joint_of(
        &mut self,
        own: TypeId,
        failed: &Failed,
        steps: &mut usize,
        depth: usize,
    ) -> Option<TypeId> {
        let depth = depth.checked_sub(1)?;
        let views = [failed.whole.as_slice(), &failed.only_read].concat();
        if self.is_array_type(own) && views.iter().all(|&view| self.is_array_type(view)) {
            let element = |c: &mut Self, array| c.get_type_arguments(array).first().copied();
            let held = element(self, own)?;
            let mut slot = Slot::default();
            for &view in &failed.whole {
                let element = element(self, view)?;
                if self.is_readonly_array_type(view) {
                    slot.readonly.push(element);
                } else {
                    slot.writable.push(element);
                }
            }
            for &view in &failed.only_read {
                slot.only_read.push(element(self, view)?);
            }
            for (view, _) in &failed.copied {
                slot.readonly.extend(self.part_type(*view, &Part::Element));
            }
            let element = self.joint_slot(Some(held), &slot, steps, depth)?;
            return Some(self.create_array_type(element));
        }
        if !views
            .iter()
            .chain([&own])
            .all(|&ty| self.has_members_alone(ty))
        {
            return match views.as_slice() {
                [only] => Some(*only),
                _ => None,
            };
        }
        let members = self.symbols.new_table();
        let mut names: FxHashSet<Name> = FxHashSet::default();
        let asked = views.len().saturating_add(failed.copied.len());
        for &ty in [own].iter().chain(&views) {
            for property in self.get_properties_of_type(ty) {
                let name = self.sym(property).name.clone();
                if !names.insert(name.clone()) {
                    continue;
                }
                *steps = steps.checked_sub(asked)?;
                let own = (ty == own).then_some(property);
                let member = self.joint_member(own, failed, &name, (&mut *steps, depth))?;
                self.symbols.set(members, &name, member);
            }
        }
        // (It lists all that the literal has, so an index signature may take it.)
        let literal = self
            .objects_of(own)
            .first()
            .map_or(SymbolId::NIL, |&made| self.ty(made).symbol);
        Some(self.new_anonymous_type(literal, members, &[], &[], &[]))
    }

    /// The member `name` of the joint type of the views `failed` and of a type
    /// whose own is `own`.
    fn joint_member(
        &mut self,
        own: Option<SymbolId>,
        failed: &Failed,
        name: &Name,
        (steps, depth): (&mut usize, usize),
    ) -> Option<SymbolId> {
        let held = own.map(|own| self.get_type_of_symbol(own));
        let mut slot = Slot::default();
        // (The member whose modifiers the joint one has: one that is written.)
        let mut like = own;
        for &view in &failed.whole {
            let property = self.get_property_of_type(view, name);
            if property.is_nil() {
                continue;
            }
            let ty = self.get_type_of_symbol(property);
            // (A method is no place that a view writes, D-933.)
            let written = !self.is_readonly_symbol(property)
                && !self.sym(property).flags.intersects(SymbolFlags::METHOD);
            // (What the literal's own member serves asks for no other.)
            if held.is_some_and(|held| {
                self.is_held_as(held, ty) && (!written || self.is_held_as(ty, held))
            }) {
                continue;
            }
            if like.is_none() || written && slot.writable.is_empty() {
                like = Some(property);
            }
            if written {
                slot.writable.push(ty);
            } else {
                slot.readonly.push(ty);
            }
        }
        for &view in &failed.only_read {
            let property = self.get_property_of_type(view, name);
            if property.is_nil() {
                continue;
            }
            let ty = self.get_type_of_symbol(property);
            if !held.is_some_and(|held| self.is_only_read_as(held, ty)) {
                like = like.or(Some(property));
                slot.only_read.push(ty);
            }
        }
        // (A copy holds the value of a member that there is, in its own place.)
        if let Some(held) = held {
            let member = Part::Member(name.clone());
            for (view, over) in &failed.copied {
                if !over.contains(name)
                    && let Some(ty) = self.part_type(*view, &member)
                    && !self.is_held_as(held, ty)
                {
                    slot.readonly.push(ty);
                }
            }
        }
        let like = like?;
        let ty = match held {
            Some(held) if slot.is_empty() => held,
            _ => self.joint_slot(held, &slot, steps, depth)?,
        };
        Some(self.create_symbol_with_type(like, ty))
    }

    /// The type of a place that a type has at `own`, if it has it, and views at
    /// the types of `slot`. One that a view may write is of that view's type,
    /// which no other may differ from: a write gives it any value of the type.
    /// One that they only read is of the value's own, with the members of an
    /// object there that each view asks for.
    fn joint_slot(
        &mut self,
        own: Option<TypeId>,
        slot: &Slot,
        steps: &mut usize,
        depth: usize,
    ) -> Option<TypeId> {
        if let Some(&written) = slot.writable.first() {
            return Some(written);
        }
        // (No view writes it: it is never there.)
        let Some(own) = own else {
            return Some(self.undefined_type);
        };
        // (An empty array is of what is asked first.)
        if let Some(&read) = slot.only_read.first()
            && self.is_empty_array_literal_type(own)
        {
            return Some(read);
        }
        let object = self.object_part(own, own)?;
        let mut whole = Vec::with_capacity(slot.readonly.len());
        for &ty in &slot.readonly {
            let part = self.object_part(ty, own)?;
            self.add_distinct(&mut whole, part);
        }
        let mut only_read = Vec::with_capacity(slot.only_read.len());
        for &ty in &slot.only_read {
            let part = self.object_part(ty, own)?;
            self.add_distinct(&mut only_read, part);
        }
        let failed = Failed {
            whole,
            only_read,
            copied: Vec::new(),
        };
        let joint = self.joint_of(object, &failed, steps, depth)?;
        let mut types = self.union_members(own);
        types.retain(|&member| member != object);
        types.push(joint);
        Some(self.get_union_type(&types))
    }

    /// Whether the type `ty`, or each member of the union it is, is an object
    /// type of properties alone.
    fn has_members_alone(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            self.ty(member)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                && !self.is_array_type(member)
                && !self.is_tuple_type(member)
                && self.get_index_infos_of_type(member).is_empty()
                && self
                    .get_signatures_of_type(member, SignatureKind::CALL)
                    .is_empty()
                && self
                    .get_signatures_of_type(member, SignatureKind::CONSTRUCT)
                    .is_empty()
        })
    }
}
