//! The class forms TypeScript types otherwise than JavaScript runs them
//! (the operator's O-152 to O-158, D-430, INT-068; O-159 to O-162, D-450,
//! and O-166, O-167, D-497, INT-078): rules of the layer after the check
//! (D-231), which only add their errors (STC0037) in `submilli` mode, each
//! with its repair, and the readings of those forms that the lowering
//! shares with them (it refuses each form the rules reject, and the rule's
//! error covers that refusal, INT-026).
//!
//! - **O-152**, row `super-call-value`: the value of `super(…)` used,
//!   which TypeScript types `void` and JavaScript gives as the instance
//!   ([`is_super_call_value_used`]), where the pin accepts the call.
//! - **O-153**, row `new-target-function`: `new.target` of a function
//!   declaration or expression (past arrow functions), which TypeScript
//!   types as the function and JavaScript gives as `undefined`, since a
//!   function is never constructed in `submilli` mode.
//! - **O-154**, row `super-object-literal`: `super` in an object literal's
//!   method or accessor (past arrow functions), which TypeScript types
//!   `any` and whose `this` the method's call decides.
//! - **O-155**, row `computed-name-key`: a class member's computed name of
//!   a signed number literal that the pin names otherwise than JavaScript
//!   keys it (`[-0]`, `[+1]`; [`signed_name_keyed_otherwise`]).
//! - **O-156**, row `accessor-half-redefinition`, with **O-159**, row
//!   `setter-over-getter`, and **O-166**, row `super-write-below-setter`:
//!   a setter a class declares alone, not abstract, where the member of
//!   its name it inherits is readable: the nearest that declares a getter
//!   (a pair or a getter alone, an instance's or a static's; an abstract
//!   one too, past abstract members that declare none), or, of a static,
//!   the nearest concrete one where it is a field: a read through the
//!   base's type, or through `super`, gives `undefined` at the base's type
//!   ([`Rules::half_accessor`]).
//! - **O-157**, row `static-method-value-this`: a static method whose body
//!   reads `this` or calls through `super` ([`reads_this_of_its_own`]),
//!   read as a value (an access, or an object binding pattern's element):
//!   its call as a value runs it with `this` `undefined`.
//! - **O-158**, row `this-spread`, with **O-162**, row
//!   `this-mapped-spread`: a spread of a value of a class's `this` type
//!   into an object literal, which TypeScript types as `this` and
//!   JavaScript copies as a plain object of the instance's own fields; or
//!   of a mapped type over `this` that keeps a member of the class that is
//!   not spreadable (TypeScript's `isSpreadableProperty`: a method or an
//!   accessor), not optional ([`Rules::holds_this`]).
//! - **O-160**, row `static-this-construct`: a subclass's constructor
//!   that does not take the arguments of a `new this(…)` in a static
//!   method or accessor of a class it extends, which runs on it, or a
//!   generic subclass of no instance of the `new`'s type
//!   (`this_construct`, the criterion the lowering shares).
//! - **O-161**, row `super-write-narrowing`: a read through `super` of a
//!   static field that a write through `super` before it narrowed: the
//!   write gives the class `this` is an own property, and the read reads
//!   the base's ([`Rules::super_write_narrowed`]).
//! - **O-167**, row `abstract-this-construct`: an abstract class that
//!   declares abstract members, below a class whose static method or
//!   accessor constructs `this`, which TypeScript checks against the
//!   base's constructor (no TS2511): the instance lacks the members.
//!
//! What it does not own: what the checker reports of the same programs
//! (each rejected program is one TypeScript accepts; a form the pin
//! rejects, such as `super(…)` outside a constructor, is the checker's
//! error), and the lowering's refusals of these forms (`lowering`), which
//! the rules' errors cover.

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

use std::rc::Rc;

use crate::diagnostic::{Diagnostic, Stc};
use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::Ast;
use crate::prelude::{
    CheckMode, Checker, FlowFlags, FlowNodeId, ModifierFlags, Name, Node, ObjectFlags, SymbolFlags,
    SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId, get_class_extends_heritage_element,
    get_new_target_container, get_source_file_of_node, get_super_container,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};
use crate::this_construct::{NotTaken, SubclassArguments, ThisArguments};

/// The STC0037 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let mut rules = Rules {
        checker: pool.checker(),
        ast,
        reads_this: FxHashMap::default(),
        static_method_names: static_method_names(ast, files),
        constructs: FxHashMap::default(),
        reported: FxHashSet::default(),
        super_writes: FxHashMap::default(),
        reduce_stacks: vec![(FlowNodeId::NIL, 0)],
        reduce_stack_ids: FxHashMap::default(),
        flow_queries: FLOW_QUERY_BUDGET,
        sources: files.roots().collect(),
        instances: crate::this_construct::Instances::default(),
        subclass_arguments: FxHashMap::default(),
        spread_properties: FxHashMap::default(),
        unspreadable_members: FxHashMap::default(),
        unspreadable: FxHashMap::default(),
        takes_member: FxHashMap::default(),
    };
    // Each finding in the file of its node, which O-160's may take from
    // another file than the class's (an inherited constructor's
    // parameter): by the file's place among the caller's, then position.
    let order: FxHashMap<Node, usize> = files
        .roots()
        .enumerate()
        .map(|(index, root)| (root, index))
        .collect();
    let mut found: Vec<(usize, Node, i32, i32, Finding)> = Vec::new();
    for root in files.roots() {
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            rules.findings(node, &mut |at, finding| {
                let file = get_source_file_of_node(ast, at);
                // (The rules report in a caller's file, `Rules::sources`.)
                let place = order.get(&file).copied().unwrap_or(usize::MAX);
                found.push((
                    place,
                    file,
                    get_token_pos_of_node(ast, at, file, false),
                    at.end(ast),
                    finding,
                ));
            });
        }
    }
    found.sort_by_key(|(place, _, start, end, _)| (*place, *start, *end));
    let mut diagnostics = Vec::new();
    for (_, file, start, end, finding) in found {
        let (message, help) = finding.message();
        diagnostics.push(
            Diagnostic::stc(Stc::ClassForm, files.span(file, start, end)?, message)
                .with_note(help)
                .with_rule(finding.row()),
        );
    }
    Ok(diagnostics)
}

/// The names of the static methods of a body that the caller's sources
/// declare (one walk of the syntax): a name, a string or a number as
/// written, a computed name of a literal by the literal; any other
/// computed name (`static [k]()`) may be any name.
struct StaticMethodNames {
    names: FxHashSet<String>,
    any: bool,
}

impl StaticMethodNames {
    fn may_name(&self, name: &str) -> bool {
        self.any || self.names.contains(name)
    }
}

fn static_method_names(ast: &Ast, files: &Files<'_>) -> StaticMethodNames {
    let mut names = FxHashSet::default();
    let mut any = false;
    for root in files.roots() {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if node.kind(ast) == SyntaxKind::MethodDeclaration
                && node.body(ast).is_some()
                && node.modifier_flags(ast).intersects(ModifierFlags::STATIC)
            {
                let name = node.name(ast);
                // (No pattern names a private name.)
                if name.kind(ast) == SyntaxKind::PrivateIdentifier {
                    continue;
                }
                match literal_key(ast, name) {
                    Some(literal) => {
                        names.insert(text_of(literal.text(ast)));
                    }
                    None => any = true,
                }
            }
        }
    }
    StaticMethodNames { names, any }
}

/// The node that names the property of the name `name` (a method's or a
/// pattern element's key) by its text: a name, a string or a number, or
/// a computed name's literal (`["m"]`); `None` for another computed name.
/// The pre-check of names and the pattern's reading share it, so that
/// they agree.
fn literal_key(ast: &Ast, name: Node) -> Option<Node> {
    match name.kind(ast) {
        SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral => {
            Some(name)
        }
        SyntaxKind::ComputedPropertyName
            if matches!(
                name.expression(ast).kind(ast),
                SyntaxKind::StringLiteral
                    | SyntaxKind::NumericLiteral
                    | SyntaxKind::NoSubstitutionTemplateLiteral
            ) =>
        {
            Some(name.expression(ast))
        }
        _ => None,
    }
}

/// Whether the pattern's element `element` binds a value: its pattern is
/// of a variable, of a parameter of a function of a body, or of an
/// element of such a pattern; not of a parameter of a signature (a
/// function type, an interface's method, an overload), which reads no
/// value.
fn binds_values(ast: &Ast, element: Node) -> bool {
    let mut declaration = element.parent(ast).parent(ast);
    while declaration.kind(ast) == SyntaxKind::BindingElement {
        declaration = declaration.parent(ast).parent(ast);
    }
    if declaration.kind(ast) != SyntaxKind::Parameter {
        return true;
    }
    let function = declaration.parent(ast);
    function.is_some() && function.body(ast).is_some()
}

/// What a rule found at a node.
#[derive(Debug)]
enum Finding {
    /// O-152: the value of `super(…)` is used.
    SuperCallValue,
    /// O-153: `new.target` of a function.
    NewTargetOfFunction,
    /// O-154: `super` in an object literal's method.
    ObjectLiteralSuper,
    /// O-155: the computed name `[written]`, which JavaScript keys `key`.
    SignedName(SignedName),
    /// O-156, O-159, O-166: the setter `name` hides the member of its
    /// name that `base` declares (`hidden`), of the type `getter`;
    /// `access` reads the base's (`.g`, `["g"]`, `[k]`).
    HalfAccessor {
        name: String,
        access: String,
        base: String,
        getter: String,
        is_static: bool,
        hidden: Hidden,
    },
    /// O-157: the static method read as `access`, which reads `this` so,
    /// read as a value: by its receiver where that is written as a name,
    /// `this` or `super` (`C.m`, `C["m"]`, `this.m`; a pattern's source
    /// `K`), whose repair `() => C.m()` calls the same method; else by
    /// the member alone (`m`), whose class the read may choose (`(k ? C :
    /// D).m`, a parameter's pattern).
    StaticMethodValue {
        access: String,
        named: bool,
        reads: ThisRead,
    },
    /// O-158, O-162: a spread of `this`, or (`mapped`) of a mapped type
    /// over it that keeps a method or an accessor.
    ThisSpread { mapped: bool },
    /// O-160: `new this(…)` in the static member `member` of the class
    /// `base` constructs the class `class` where it runs on it, whose
    /// constructor (the class `owner`'s: its own, or one it inherits) does
    /// not take its arguments (`reason`); `inherited` where that
    /// constructor is not the class's own (its class's own comparison
    /// takes the arguments, or it is a declaration file's).
    ThisConstruct {
        member: String,
        base: String,
        class: String,
        owner: String,
        inherited: bool,
        reason: NotConstructed,
    },
    /// O-161: the read `access` through `super` of the static field
    /// `name` of `base`, which a write through `super` narrowed.
    SuperWriteNarrowed {
        access: String,
        name: String,
        base: String,
    },
    /// O-167: the abstract class `class` declares the abstract member
    /// `member`, which `new this(…)` in the static member `constructing`
    /// of a class above it does not define.
    AbstractThisConstruct {
        class: String,
        member: String,
        constructing: String,
    },
}

/// What a setter alone hides ([`Finding::HalfAccessor`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hidden {
    /// A getter (O-156's pair, `with_setter`; O-159's getter alone),
    /// which `super` reads.
    Getter { with_setter: bool },
    /// An abstract getter (O-159's abstract pair), which `super` cannot
    /// read (the pin's TS2513).
    AbstractGetter,
    /// A static field (O-166).
    Field,
}

/// Why a subclass's constructor does not take the arguments of a `new` of
/// `this` ([`Finding::ThisConstruct`]).
#[derive(Debug)]
enum NotConstructed {
    /// Its parameter `parameter` does not take the argument there.
    Narrower { parameter: String },
    /// It requires its parameter `parameter`, which the call may leave
    /// out.
    Required { parameter: String },
    /// No instance of the generic class is of the `new`'s type,
    /// `constructed`.
    NoInstance { constructed: String },
}

impl Finding {
    /// The finding's row of `docs/divergences.md`.
    fn row(&self) -> &'static str {
        match self {
            Finding::SuperCallValue => "super-call-value",
            Finding::NewTargetOfFunction => "new-target-function",
            Finding::ObjectLiteralSuper => "super-object-literal",
            Finding::SignedName(_) => "computed-name-key",
            Finding::HalfAccessor { hidden, .. } => match hidden {
                Hidden::Getter { with_setter: true } => "accessor-half-redefinition",
                Hidden::Getter { with_setter: false } | Hidden::AbstractGetter => {
                    "setter-over-getter"
                }
                Hidden::Field => "super-write-below-setter",
            },
            Finding::StaticMethodValue { .. } => "static-method-value-this",
            Finding::ThisSpread { mapped: false } => "this-spread",
            Finding::ThisSpread { mapped: true } => "this-mapped-spread",
            Finding::ThisConstruct { .. } => "static-this-construct",
            Finding::SuperWriteNarrowed { .. } => "super-write-narrowing",
            Finding::AbstractThisConstruct { .. } => "abstract-this-construct",
        }
    }

    /// The message and the repair of the finding.
    fn message(&self) -> (String, String) {
        match self {
            Finding::SuperCallValue => (
                "the value of `super(…)` is used: TypeScript types it `void`, but it is the instance"
                    .to_string(),
                "call `super(…);` as a statement, then use `this`".to_string(),
            ),
            Finding::NewTargetOfFunction => (
                "`new.target` in a function is always `undefined`: a function is never constructed"
                    .to_string(),
                "remove it, or declare a class and read `new.target` in its constructor"
                    .to_string(),
            ),
            Finding::ObjectLiteralSuper => (
                "`super` is only valid inside a class method or constructor body".to_string(),
                "declare a class that extends the base, or call the function directly \
                 (`Object.prototype.toString` has no Submilli form: write the string you need)"
                    .to_string(),
            ),
            Finding::SignedName(SignedName {
                source,
                written,
                key,
            }) => (
                format!(
                    "the member name `{source}` is the key `\"{key}\"` in JavaScript, but TypeScript names it `\"{written}\"`"
                ),
                format!("write the key JavaScript gives: `[{key}]` or `{key}`"),
            ),
            Finding::HalfAccessor {
                name,
                access,
                base,
                getter,
                is_static,
                hidden,
            } => {
                let modifier = if *is_static { "static " } else { "" };
                let kind = match hidden {
                    Hidden::Getter { .. } | Hidden::AbstractGetter => "getter",
                    Hidden::Field => "field",
                };
                // (An abstract getter has no body `super` may read.)
                let body = match hidden {
                    Hidden::Getter { .. } | Hidden::Field => format!("return super{access};"),
                    Hidden::AbstractGetter => "…".to_string(),
                };
                (
                    format!(
                        "the setter `{name}` hides the {kind} `{name}` of `{base}`: a read of `{name}` gives `undefined`"
                    ),
                    match hidden {
                        Hidden::Getter { .. } | Hidden::AbstractGetter => format!(
                            "declare the getter too: `{modifier}override get {name}(): {getter} {{ {body} }}`"
                        ),
                        Hidden::Field => format!(
                            "declare the getter too: `{modifier}override get {name}(): {getter} {{ {body} }}`, or rename the setter or the field"
                        ),
                    },
                )
            }
            Finding::StaticMethodValue {
                access,
                named,
                reads,
            } => {
                let message = match reads {
                    ThisRead::This => format!(
                        "the static method `{access}` reads `this`, which is `undefined` where it is called as a value"
                    ),
                    ThisRead::Super => format!(
                        "the static method `{access}` calls through `super`, which passes `this`, `undefined` where it is called as a value"
                    ),
                };
                let call = if *named {
                    format!("call it through its class, `() => {access}()`")
                } else {
                    "call it through its class".to_string()
                };
                let help = match reads {
                    ThisRead::This => format!("{call}, or name the class instead of `this` in it"),
                    ThisRead::Super => call,
                };
                (message, help)
            }
            Finding::ThisSpread { .. } => (
                "a spread of `this` copies its own fields only, not its class's methods".to_string(),
                "copy the fields by name, or spread a value typed by an interface of the fields"
                    .to_string(),
            ),
            Finding::ThisConstruct {
                member,
                base,
                class,
                owner,
                inherited,
                reason,
            } => {
                let runs = format!(
                    "`new this(…)` in the static member `{member}` constructs `{class}` where it runs on it"
                );
                let constructor = if !inherited {
                    format!("`{class}`'s constructor")
                } else {
                    format!("`{owner}`'s constructor, which `{class}` inherits,")
                };
                let message = match reason {
                    NotConstructed::Narrower { parameter } => format!(
                        "{runs}, and the parameter {parameter} of {constructor} does not take the type of `{base}`'s parameter at its position, which TypeScript checks the arguments against"
                    ),
                    NotConstructed::Required { parameter } => format!(
                        "{runs}, and {constructor} requires the parameter {parameter}, which a call TypeScript checks against `{base}`'s constructor may leave out"
                    ),
                    NotConstructed::NoInstance { constructed } => format!(
                        "{runs}, and no instance of `{class}` is of the type TypeScript gives the `new`, `{constructed}`"
                    ),
                };
                let help = match reason {
                    NotConstructed::NoInstance { .. } => format!(
                        "construct the class by name in `{member}`, or extend `{base}` with type arguments that give its instances that type"
                    ),
                    // (An inherited constructor that takes the arguments for
                    // its own class, or a declaration file's, is repaired in
                    // the class constructed.)
                    NotConstructed::Narrower { .. } | NotConstructed::Required { .. }
                        if *inherited =>
                    {
                        format!(
                            "declare a constructor in `{class}` that takes the parameters of `{base}`'s, or construct the class by name in `{member}`"
                        )
                    }
                    NotConstructed::Narrower { .. } | NotConstructed::Required { .. } => format!(
                        "give `{owner}`'s constructor the parameters of `{base}`'s, or construct the class by name in `{member}`"
                    ),
                };
                (message, help)
            }
            Finding::SuperWriteNarrowed { access, name, base } => (
                format!(
                    "`{access}` reads the static field `{name}` of `{base}`, which the write through `super` before it does not change (the write gives the class `this` is an own property `{name}`): TypeScript's narrowing of the read to the written value is wrong"
                ),
                format!(
                    "read the written value through `{}`, or keep it in a local",
                    access.replacen("super", "this", 1)
                ),
            ),
            Finding::AbstractThisConstruct {
                class,
                member,
                constructing,
            } => (
                format!(
                    "the abstract class `{class}` declares the abstract member `{member}`, but `new this(…)` in the static member `{constructing}` constructs a `{class}` without it where it runs on `{class}`"
                ),
                format!(
                    "construct the class by name in `{constructing}` (a parameter of the class to construct waits for classes as values, row `construct-signatures`)"
                ),
            ),
        }
    }
}

/// The rules over one program's check.
struct Rules<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    /// What each static method's declaration reads of its own (`this` or
    /// `super`), walked once whatever the number of its reads.
    reads_this: FxHashMap<Node, Option<ThisRead>>,
    /// The names of the sources' static methods of a body, which a
    /// pattern's element must name to be asked about.
    static_method_names: StaticMethodNames,
    /// The `new this(…)` expressions of each class's static methods and
    /// accessors (by its declaration), with their members: walked once,
    /// whatever the number of its subclasses.
    constructs: FxHashMap<Node, Rc<[(Node, Node)]>>,
    /// The nodes an O-160 finding is at, each reported once: a
    /// constructor that several subclasses inherit, or that several
    /// `new this(…)` reach, is one error.
    reported: FxHashSet<Node>,
    /// Whether a write through `super` of a static field (its symbol)
    /// narrows a read of the form [`Reference`] at the flow node (O-161):
    /// the reads of one field and one form share their walks.
    super_writes: FxHashMap<(SymbolId, Reference, Walked), bool>,
    /// The stacks of reduce labels O-161's walks go below, interned so a
    /// walk's state is a number ([`Walked::below`]): at each index, the
    /// stack's innermost reduce label and the index of the stack around
    /// it; index 0 the empty stack (its entry unused).
    reduce_stacks: Vec<(FlowNodeId, usize)>,
    /// The index in `reduce_stacks` of each stack, by its innermost reduce
    /// label and the index of the stack around it.
    reduce_stack_ids: FxHashMap<(usize, FlowNodeId), usize>,
    /// The checker's flow queries O-161's walks may still ask, of
    /// [`FLOW_QUERY_BUDGET`] per program.
    flow_queries: usize,
    /// The caller's files (their roots): a finding's node is in one.
    sources: FxHashSet<Node>,
    /// The bases' instances of the classes O-160 compares (each class's
    /// chain walked once).
    instances: crate::this_construct::Instances,
    /// The type arguments a generic subclass's `new this(…)` constructs
    /// (O-160), by the `new`'s type, the class and the base: each site of
    /// the same `new` shares them.
    subclass_arguments: FxHashMap<(TypeId, SymbolId, SymbolId), SubclassArguments>,
    /// Of a mapped type a spread copies, its properties of a type that
    /// admits no `undefined` and not optional (O-162).
    spread_properties: FxHashMap<TypeId, Rc<Named<TypeId>>>,
    /// Of a class's `this` type, its instance's members that are not
    /// spreadable (O-162).
    unspreadable_members: FxHashMap<TypeId, Rc<Named<SymbolId>>>,
    /// Whether a mapped type keeps a member of the class of a `this` type
    /// that is not spreadable (the type, the `this`; O-162).
    unspreadable: FxHashMap<(TypeId, TypeId), bool>,
    /// Whether a property's type (the type, the `this`, the member) takes
    /// the instance's member (O-162, [`Rules::takes_member`]).
    takes_member: FxHashMap<(TypeId, TypeId, SymbolId), bool>,
}

/// Values by name, in the order they were found (O-162's properties and
/// members, each side looked up in the other).
#[derive(Default)]
struct Named<T> {
    order: Vec<(Name, T)>,
    by_name: FxHashMap<Name, T>,
}

impl<T: Copy> Named<T> {
    /// Adds `value` of the name `name` (the first of a name kept).
    fn push(&mut self, name: Name, value: T) {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.by_name.entry(name) {
            entry.insert(value);
            self.order.push((name, value));
        }
    }
}

/// The types [`Rules::holds_type`] visits per search at most (O-162).
const MAX_HELD_STEPS: usize = 256;

/// The checker's flow queries O-161's walks ask per program at most
/// ([`Rules::reaches_super_write`]'s declared-type stop). Each query walks
/// the flow graph back from its node in its turn, sharing nothing with the
/// others, so the reads of many fields after many joins would cost each
/// field's joins squared; past the budget the walks take no stop, the
/// fail-safe answer: a read narrowed by a test alone, after a write through
/// `super` whose narrowing a join or a declared write undid, is rejected
/// too (no program the rule must reject passes). A program of thousands of
/// joins between such writes and reads meets it.
const FLOW_QUERY_BUDGET: usize = 4096;

/// A state of O-161's walk of the flow graph back from a read: the flow
/// node, and the stack of reduce labels (after a `finally`) it is walked
/// below whose targets it has not passed, by its index in
/// `Rules::reduce_stacks` (0 for none); see
/// [`Rules::reaches_super_write`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Walked {
    flow: FlowNodeId,
    below: usize,
}

impl Rules<'_, '_, '_> {
    /// Reports each finding at `node` to `report`, with the node it is at.
    fn findings(&mut self, node: Node, report: &mut dyn FnMut(Node, Finding)) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::CallExpression
                if node.expression(ast).kind(ast) == SyntaxKind::SuperKeyword
                    && is_in_derived_constructor_body(ast, node)
                    && !is_returned(ast, node)
                    && is_super_call_value_used(ast, node) =>
            {
                report(node, Finding::SuperCallValue);
            }
            SyntaxKind::MetaProperty
                if node.keyword_token(ast) == SyntaxKind::NewKeyword
                    && is_new_target_of_function(ast, node) =>
            {
                report(node, Finding::NewTargetOfFunction);
            }
            SyntaxKind::SuperKeyword if is_object_literal_super(ast, node) => {
                // At the access through it, as the lowering's refusal is. (A
                // `super` that is no access and no call is the parser's
                // error, where no rule runs: at the keyword, a defence.)
                let parent = node.parent(ast);
                let at = if is_super_access(ast, parent) {
                    parent
                } else {
                    node
                };
                report(at, Finding::ObjectLiteralSuper);
            }
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
                if crate::ast::is_class_like(ast, node.parent(ast)) =>
            {
                let name = node.name(ast);
                if let Some(signed) = signed_name_keyed_otherwise(ast, name) {
                    report(name, Finding::SignedName(signed));
                }
                if node.kind(ast) == SyntaxKind::SetAccessor
                    && let Some(finding) = self.half_accessor(node)
                {
                    report(name, finding);
                }
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                if let Some(finding) = self.static_method_value(node) {
                    report(node, finding);
                }
                if let Some(finding) = self.super_write_narrowed(node) {
                    report(node, finding);
                }
            }
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => {
                self.this_construct_findings(node, report);
            }
            SyntaxKind::BindingElement
                if node.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern =>
            {
                if let Some(finding) = self.static_method_bound(node) {
                    report(node, finding);
                }
            }
            SyntaxKind::SpreadAssignment => {
                if let Some(mapped) = self.holds_this(node.expression(ast)) {
                    report(node, Finding::ThisSpread { mapped });
                }
            }
            _ => {}
        }
    }

    /// Whether a class (a declaration or an expression) declares the
    /// member `symbol` by a declaration of the kind `kind` (a getter, a
    /// setter): its symbol's flags count an interface's merged with the
    /// class too, which defines nothing (I-345).
    fn class_declares(&self, symbol: SymbolId, kind: SyntaxKind) -> bool {
        class_declares(self.checker, self.ast, symbol, kind)
    }

    /// O-156, O-159, O-166: the setter `setter`, not abstract, which its
    /// class declares with no getter of its name, where the member of that
    /// name the class inherits (from its base's instance type, or for a
    /// static from its base's constructor) is readable
    /// ([`hidden_by_setter`]).
    fn half_accessor(&mut self, setter: Node) -> Option<Finding> {
        let ast = self.ast;
        let (base, inherited, hidden) = setter_hides(self.checker, ast, setter)?;
        let is_static = setter.modifier_flags(ast).intersects(ModifierFlags::STATIC);
        let getter = self.checker.get_type_of_symbol(inherited);
        let getter = self.checker.type_to_string(getter);
        // The class that declares the member; one of no name of its own (a
        // class expression's) or no declaration's is named by the base's
        // type.
        let owner = self.checker.sym(inherited).parent;
        let base = if owner.is_nil() || self.checker.sym(owner).name.is_internal() {
            self.checker.type_to_string(base)
        } else {
            self.symbol_name(owner)
        };
        // The name as written: a setter found here is named by a name, a
        // literal, or a computed name the checker binds, of a literal or an
        // entity name (`[Symbol.iterator]`), all of a bounded size; one of
        // another computed name has no name of its own (`__computed`), which
        // no base's member has.
        let name_node = setter.name(ast);
        let written = text_of(&get_text_of_node(ast, name_node));
        let access = match name_node.kind(ast) {
            SyntaxKind::Identifier => format!(".{written}"),
            SyntaxKind::ComputedPropertyName => written.clone(),
            _ => format!("[{written}]"),
        };
        Some(Finding::HalfAccessor {
            name: written,
            access,
            base,
            getter,
            is_static,
            hidden,
        })
    }

    /// O-157 of a pattern: the element `element` of an object binding
    /// pattern (`const { m } = C`, `{ m: f }`) that reads a static method
    /// whose body reads `this` or calls through `super`.
    fn static_method_bound(&mut self, element: Node) -> Option<Finding> {
        let ast = self.ast;
        // A rest copies own properties, not a class's methods.
        if element.dot_dot_dot_token(ast).is_some() || !binds_values(ast, element) {
            return None;
        }
        let property = element.property_name(ast);
        let key = if property.is_some() {
            property
        } else {
            element.name(ast)
        };
        // A computed key of a literal (`{ ["m"]: f }`); one of another
        // expression (`{ [k]: f }`) is I-342's.
        let key = literal_key(ast, key)?;
        let text = text_of(key.text(ast));
        // (No query where no static method of the sources has the name.)
        if !self.static_method_names.may_name(&text) {
            return None;
        }
        let name = ast.names.find(&text)?;
        self.checker.begin_query();
        let source = self.checker.get_type_for_binding_element_parent(
            element.parent(ast).parent(ast),
            CheckMode::NORMAL,
        );
        if source.is_nil() {
            return None;
        }
        let symbol = self.checker.get_property_of_type(source, &name);
        let reads = self.static_method_reads(symbol)?;
        // The source as written where it is a name (`const { m } = K`),
        // else the method's class.
        let declaration = element.parent(ast).parent(ast);
        let named_source = (declaration.kind(ast) == SyntaxKind::VariableDeclaration)
            .then(|| declaration.initializer(ast))
            .filter(|initializer| {
                initializer.is_some()
                    && matches!(
                        initializer.kind(ast),
                        SyntaxKind::Identifier | SyntaxKind::ThisKeyword
                    )
            });
        let (access, named) = match named_source {
            Some(initializer) => (
                format!("{}.{text}", text_of(&get_text_of_node(ast, initializer))),
                true,
            ),
            None => (text, false),
        };
        Some(Finding::StaticMethodValue {
            access,
            named,
            reads,
        })
    }

    /// What the static method `symbol` (its declaration of a body) reads
    /// that its call as a value leaves `undefined`; `None` for no static
    /// method, or one that reads neither.
    fn static_method_reads(&mut self, symbol: SymbolId) -> Option<ThisRead> {
        let ast = self.ast;
        if symbol.is_nil() {
            return None;
        }
        let data = self.checker.sym(symbol);
        if !data.flags.intersects(SymbolFlags::METHOD) {
            return None;
        }
        let declaration = data.declarations.iter().copied().find(|declaration| {
            declaration.kind(ast) == SyntaxKind::MethodDeclaration
                && declaration.body(ast).is_some()
                && declaration
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::STATIC)
        })?;
        if let Some(reads) = self.reads_this.get(&declaration) {
            return *reads;
        }
        let reads = reads_this_of_its_own(self.checker, ast, declaration);
        self.reads_this.insert(declaration, reads);
        reads
    }

    /// O-157: the access `node` (`C.m`, `C["m"]`, `this.m`, `super.m`) of a
    /// static method whose body reads `this` or calls through `super`,
    /// read as a value: neither called through the access (in parentheses
    /// or a cast too, which keep JavaScript's receiver) nor written.
    fn static_method_value(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        if is_called_through(ast, node) || is_written_only(ast, node) {
            return None;
        }
        let symbol = self.checker.typed_facts().expression(node)?.symbol?;
        let reads = self.static_method_reads(symbol)?;
        let (access, named) = self.access_name(node, symbol);
        Some(Finding::StaticMethodValue {
            access,
            named,
            reads,
        })
    }

    /// O-161: the access `node` through `super` (`super.s`, `super["s"]`)
    /// of a static field, read (not a write's target alone), at a type the
    /// checker narrowed from the field's declared one, which a write
    /// through `super` of the field reaches in the flow
    /// ([`Self::reaches_super_write`]): JavaScript's write gives the class
    /// `this` is an own property, and the read reads the base's, so the
    /// narrowing to the written value is TypeScript's own unsoundness. (A
    /// narrowing by a test alone reads the base's value both times; an
    /// accessor's read and write both run its halves, which is no field's
    /// hole; a method's type is no union a write narrows; an instance's
    /// field read through `super` is the pin's TS2855.)
    fn super_write_narrowed(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        if !is_super_access(ast, node) || is_written_only(ast, node) {
            return None;
        }
        let facts = *self.checker.typed_facts().expression(node)?;
        let symbol = facts.symbol?;
        let data = self.checker.sym(symbol);
        if !data.flags.intersects(SymbolFlags::PROPERTY)
            || data
                .flags
                .intersects(SymbolFlags::GET_ACCESSOR | SymbolFlags::SET_ACCESSOR)
            || !data.declarations.iter().any(|declaration| {
                declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                    && declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::STATIC)
            })
        {
            return None;
        }
        let owner = data.parent;
        self.checker.begin_query();
        let declared = self.checker.get_type_of_symbol(symbol);
        // (A read the checker's flow analysis gave up on, the pin's TS2563,
        // is of the error type, no narrowing.)
        if facts.ty == declared
            || self.checker.is_error_type(facts.ty)
            || !self.reaches_super_write(node, symbol, declared)
        {
            return None;
        }
        let (access, _) = self.access_name(node, symbol);
        let base = self.class_name(owner);
        Some(Finding::SuperWriteNarrowed {
            access,
            name: self.symbol_name(symbol),
            base,
        })
    }

    /// Whether a write through `super` of the static field `symbol` (an
    /// assignment's flow node of a reference the checker matches with
    /// `read`, `isMatchingReference`: `super.s` and `super["s"]`) narrows
    /// the read `read`: a walk back from the read's flow node through every
    /// antecedent that reaches such a write while the checker's type of the
    /// reference there (`getFlowTypeOfReference` at that node) is not the
    /// field's `declared` type. Where it is (after a join of a branch that
    /// writes nothing, a write of the declared type), the narrowing of the
    /// read from there on is the tests' alone, which read the base's value
    /// as the read does: that path stops. The walk also ends at the
    /// function's start (the checker's walk of a property's reference does
    /// not go into the function around it) and at an unreachable node.
    ///
    /// A reduce label (after a `finally`) is walked as the checker walks
    /// it: below it, its target (the `finally`'s label) takes the reduce's
    /// antecedents (the exits of the `try` and `catch` that reach the code
    /// after the `finally`) in place of its own, which add the exceptions'
    /// edges. A query of a join between the reduce label and its target
    /// (in the `finally`), or of the target, walks through the target's
    /// own antecedents, a wider type than the checker's under the reduce,
    /// so the declared-type stop is not taken there (the reduce label's
    /// own query decided the narrowing reaches it); past the target (in
    /// the `try` and `catch`) the checker's queries are exact again, and a
    /// write's type is the assigned value's anywhere. Reduce labels nest
    /// (a `finally` in a `finally`): the walk keeps the stack of those
    /// whose targets it has not passed, the innermost's target met first.
    ///
    /// Each walk records its answers for the reads of the field after it,
    /// per node and stack of reduce labels: where it finds no write, every
    /// state it visited reaches none; where it finds one, every state on
    /// the path it took to it reaches it. A walk that meets a recorded
    /// state takes its answer, so the reads of one field walk each flow
    /// node about once per stack of reduce labels above it. The checker's
    /// flow queries are counted against [`FLOW_QUERY_BUDGET`]; past it the
    /// walk takes no declared-type stop (its fail-safe).
    fn reaches_super_write(&mut self, read: Node, symbol: SymbolId, declared: TypeId) -> bool {
        let ast = self.ast;
        let start = read.flow_node(ast);
        if start.is_nil() {
            return false;
        }
        // Reads of one form match the same writes: they share the answers.
        let key = reference_form(self.checker, ast, read).map(|form| (symbol, form));
        let first = Walked {
            flow: start,
            below: 0,
        };
        if let Some((symbol, form)) = key
            && let Some(&known) = self.super_writes.get(&(symbol, form, first))
        {
            return known;
        }
        // The properties the read's path reads, at whose calls and writes
        // the checker's walk ends its narrowing (row
        // `path-narrowing-across-calls`, O-136).
        let reads = self.checker.hook_path_reads(read, declared);
        // Each visited state, with the state the walk reached it from.
        let mut from: FxHashMap<Walked, Option<Walked>> = FxHashMap::default();
        from.insert(first, None);
        let mut pending = vec![first];
        let mut found = None;
        while let Some(state) = pending.pop() {
            let Walked { flow, below } = state;
            if state != first
                && let Some((symbol, form)) = key
                && let Some(&known) = self.super_writes.get(&(symbol, form, state))
            {
                if known {
                    found = Some(state);
                    break;
                }
                continue;
            }
            let data = flow.get_flow(ast);
            let flags = data.flags;
            let writes = flags.intersects(FlowFlags::ASSIGNMENT)
                && data.node.is_some()
                && self.checker.is_matching_reference(read, data.node);
            // A call or a write that ends the narrowing of the read's path
            // gives its declared type there (O-136): no write past it
            // narrows the read.
            if !writes
                && let Some(reads) = &reads
                && self.checker.path_narrowing_ends_at(read, reads, data)
            {
                continue;
            }
            // (The read's own node is narrowed: its caller asks.) Only a
            // join or a write of the reference can give the declared type
            // back: every other node (a test, a `switch` clause, a call, an
            // assignment of another reference, which cannot hold `super`,
            // a call node of `submilli` mode's binder, PRF-005, that does
            // not end the narrowing, above) narrows its antecedent's type or
            // keeps it, so where the type
            // at such a node is the declared one, it is at its antecedents
            // too, up to the join or write that the walk asks. Asking the
            // checker there alone keeps the walk linear in a straight run
            // of statements (each query walks back in its turn).
            if state != first
                && (writes
                    || (below == 0
                        && flags.intersects(FlowFlags::LABEL | FlowFlags::REDUCE_LABEL)
                        && crate::prelude::call_node_antecedent(data).is_none()))
                && self.take_flow_query()
                && self.checker.get_flow_type_of_reference_ex(
                    read,
                    declared,
                    declared,
                    Node::NIL,
                    flow,
                ) == declared
            {
                continue;
            }
            // The stack of reduce labels the antecedents are walked below.
            let mut next_below = below;
            let antecedents: &[FlowNodeId] = if writes {
                found = Some(state);
                break;
            } else if flags.intersects(FlowFlags::ASSIGNMENT) {
                std::slice::from_ref(&data.antecedent)
            } else if flags.intersects(FlowFlags::START | FlowFlags::UNREACHABLE) {
                &[]
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                next_below = self.push_reduce(below, flow);
                std::slice::from_ref(&data.antecedent)
            } else if flags.intersects(FlowFlags::LABEL) {
                // The innermost reduce label's target takes its
                // antecedents, and the walk past it is below the stack
                // around it (an outer one's target, met below an inner
                // one, takes its own: a superset).
                let innermost = self
                    .reduce_stacks
                    .get(below)
                    .copied()
                    .filter(|_| below != 0);
                let replaced = innermost.and_then(|(reduce, around)| {
                    reduce
                        .get_flow(ast)
                        .antecedents
                        .split_first()
                        .filter(|(target, _)| **target == flow)
                        .map(|(_, replaced)| (replaced, around))
                });
                match replaced {
                    Some((replaced, around)) => {
                        next_below = around;
                        replaced
                    }
                    None => &data.antecedents,
                }
            } else {
                // A condition, a `switch` clause, a call, an array's
                // mutation.
                std::slice::from_ref(&data.antecedent)
            };
            for &antecedent in antecedents {
                let next = Walked {
                    flow: antecedent,
                    below: next_below,
                };
                if antecedent.is_some() && !from.contains_key(&next) {
                    from.insert(next, Some(state));
                    pending.push(next);
                }
            }
        }
        let Some((symbol, form)) = key else {
            return found.is_some();
        };
        match found {
            Some(at) => {
                // The path back to the read: each of its states reaches the
                // write.
                let mut at = Some(at);
                while let Some(state) = at {
                    self.super_writes.insert((symbol, form, state), true);
                    at = from.get(&state).copied().flatten();
                }
                true
            }
            None => {
                for &visited in from.keys() {
                    self.super_writes.insert((symbol, form, visited), false);
                }
                false
            }
        }
    }

    /// O-160 and O-167 at the class `class`: for each `new this(…)` in a
    /// static method or accessor of a class it extends (which runs on it,
    /// `this` the class), its constructor that does not take the `new`'s
    /// arguments, or of a generic class no instance of the `new`'s type
    /// (`this_construct`, the lowering's criterion: each is reported once,
    /// at its constructor's parameter or the generic class's `extends`);
    /// and, of an abstract class that declares abstract members, the first
    /// of them, which the instance lacks.
    fn this_construct_findings(&mut self, class: Node, report: &mut dyn FnMut(Node, Finding)) {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(class);
        if symbol.is_nil() {
            return;
        }
        self.checker.begin_query();
        let sites = self.constructs_above(symbol);
        let Some(&(first_member, _)) = sites.first() else {
            return;
        };
        let class_name = self.class_name(symbol);
        // (A member of no name, an abstract index signature or
        // constructor, is the pin's error and declares no member an
        // instance lacks.)
        let candidates: Vec<Node> = if class
            .modifier_flags(ast)
            .intersects(ModifierFlags::ABSTRACT)
        {
            class
                .members(ast)
                .iter()
                .filter(|member| {
                    matches!(
                        member.kind(ast),
                        SyntaxKind::PropertyDeclaration
                            | SyntaxKind::MethodDeclaration
                            | SyntaxKind::GetAccessor
                            | SyntaxKind::SetAccessor
                    ) && member.name(ast).is_some()
                        && member
                            .modifier_flags(ast)
                            .intersects(ModifierFlags::ABSTRACT)
                })
                .collect()
        } else {
            Vec::new()
        };
        for abstract_member in candidates {
            let member_symbol = self.checker.get_symbol_of_declaration(abstract_member);
            // An abstract member over a base's concrete one of the name
            // (`abstract override m()`): the instance inherits the base's.
            if self.inherits_concrete(symbol, member_symbol) {
                continue;
            }
            // Named as the checker names it: a computed name of no name
            // of its own (`[k]`) is `[…]`, never its text.
            let member =
                if member_symbol.is_nil() || self.checker.sym(member_symbol).name.is_internal() {
                    "[…]".to_string()
                } else {
                    self.symbol_name(member_symbol)
                };
            report(
                abstract_member.name(ast),
                Finding::AbstractThisConstruct {
                    class: class_name.clone(),
                    member,
                    constructing: self.member_name(first_member),
                },
            );
            break;
        }
        for (member, site) in sites.iter().copied() {
            self.checker.begin_query();
            let Some(facts) = self.checker.typed_facts().expression(site).copied() else {
                continue;
            };
            let base_symbol = self.checker.get_symbol_of_declaration(member.parent(ast));
            if base_symbol.is_nil() {
                continue;
            }
            let not = match self.site_outcome(symbol, site, facts, base_symbol) {
                SiteOutcome::Taken | SiteOutcome::Undecided => continue,
                SiteOutcome::Unsound => {
                    if let Some(at) = crate::this_construct::unsound_at(ast, class)
                        && self.reported.insert(at)
                    {
                        let constructed = self.checker.type_to_string(facts.ty);
                        report(
                            at,
                            Finding::ThisConstruct {
                                member: self.member_name(member),
                                base: self.class_name(base_symbol),
                                class: class_name.clone(),
                                owner: class_name.clone(),
                                inherited: false,
                                reason: NotConstructed::NoInstance { constructed },
                            },
                        );
                    }
                    continue;
                }
                SiteOutcome::Not(not) => not,
            };
            let Some(found_at) = crate::this_construct::rejected_at(self.checker, ast, not) else {
                continue;
            };
            // An inherited constructor of another of the caller's files is
            // reported there, where its repair goes; one of none of them (a
            // declaration file's, the prelude's `Map`'s) at the class's
            // `extends`, by its position.
            let in_sources = self
                .sources
                .contains(&get_source_file_of_node(ast, found_at));
            let at = if in_sources {
                found_at
            } else {
                match crate::this_construct::unsound_at(ast, class) {
                    Some(extends) => extends,
                    None => continue,
                }
            };
            if !self.reported.insert(at) {
                continue;
            }
            // The class whose constructor it is (the class's own, or the
            // nearest one it inherits), and the class the error names as
            // constructed: that class itself where its own comparison with
            // the `new` fails at the same parameter (it is constructed
            // too), else this one.
            let (owner, constructed, inherited) = if in_sources {
                let owner = self
                    .checker
                    .get_symbol_of_declaration(found_at.parent(ast).parent(ast));
                let owner_fails_too = !owner.is_nil()
                    && owner != symbol
                    && matches!(
                        self.site_outcome(owner, site, facts, base_symbol),
                        SiteOutcome::Not(own)
                            if crate::this_construct::rejected_at(self.checker, ast, own)
                                == Some(found_at)
                    );
                let owner_name = if owner.is_nil() {
                    class_name.clone()
                } else {
                    self.class_name(owner)
                };
                let inherited = !owner.is_nil() && owner != symbol && !owner_fails_too;
                let constructed = if owner_fails_too {
                    owner_name.clone()
                } else {
                    class_name.clone()
                };
                (owner_name, constructed, inherited)
            } else {
                (self.signature_owner(not), class_name.clone(), true)
            };
            let parameter = if in_sources {
                parameter_name(ast, found_at)
            } else {
                not_taken_position(not)
            };
            let reason = match not {
                NotTaken::Required { .. } => NotConstructed::Required { parameter },
                NotTaken::Narrower { .. } | NotTaken::Unresolved => {
                    NotConstructed::Narrower { parameter }
                }
            };
            report(
                at,
                Finding::ThisConstruct {
                    member: self.member_name(member),
                    base: self.class_name(base_symbol),
                    class: constructed,
                    owner,
                    inherited,
                    reason,
                },
            );
        }
    }

    /// O-160's comparison of the class `symbol` with the `new this(…)`
    /// `site` (of the facts `facts`) in a static member of `base`: at the
    /// type arguments its base's decide, where it is generic.
    fn site_outcome(
        &mut self,
        symbol: SymbolId,
        site: Node,
        facts: crate::prelude::ExpressionFacts,
        base: SymbolId,
    ) -> SiteOutcome {
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let is_generic = self
            .checker
            .ty(declared)
            .data
            .as_interface_type()
            .is_some_and(|interface| !interface.type_parameters().is_empty());
        let decided = if is_generic {
            let key = (facts.ty, symbol, base);
            let arguments = match self.subclass_arguments.get(&key) {
                Some(known) => known.clone(),
                None => {
                    let found = crate::this_construct::subclass_type_arguments(
                        self.checker,
                        Some(&mut self.instances),
                        facts.ty,
                        symbol,
                        base,
                    );
                    self.subclass_arguments.insert(key, found.clone());
                    found
                }
            };
            match arguments {
                SubclassArguments::Decided(decided) => Some(decided),
                // (I-428's form, the lowering's refusal, owner EXT-001.)
                SubclassArguments::Undecided => return SiteOutcome::Undecided,
                SubclassArguments::Unsound => return SiteOutcome::Unsound,
            }
        } else {
            None
        };
        match crate::this_construct::takes_base_arguments(
            self.checker,
            self.ast,
            Some(&mut self.instances),
            site,
            facts.signature,
            symbol,
            decided.as_deref(),
        ) {
            ThisArguments::Not(not) => SiteOutcome::Not(not),
            _ => SiteOutcome::Taken,
        }
    }

    /// The class whose constructor the signature of `not` is, as a message
    /// names it: the declaration's container (the prelude's class `Map`,
    /// or `RegExpConstructor` of the prelude's `RegExp`), or "the base"
    /// where it has none.
    fn signature_owner(&mut self, not: NotTaken) -> String {
        let (NotTaken::Required { found, .. } | NotTaken::Narrower { found, .. }) = not else {
            return "the base".to_string();
        };
        let declaration = self.checker.sig(found).declaration;
        let owner = declaration
            .is_some()
            .then(|| {
                self.checker
                    .get_symbol_of_declaration(declaration.parent(self.ast))
            })
            .filter(|owner| owner.is_some());
        match owner {
            Some(owner) => self.class_name(owner),
            None => "the base".to_string(),
        }
    }

    /// The static methods' and accessors' `new this(…)` expressions of the
    /// classes the class `class` extends (each with its member), nearest
    /// first: each class's walked once ([`Self::constructs`]).
    fn constructs_above(&mut self, class: SymbolId) -> Vec<(Node, Node)> {
        let ast = self.ast;
        let mut sites = Vec::new();
        let mut declared = self.checker.get_declared_type_of_symbol(class);
        let mut seen = FxHashSet::default();
        for _ in 0..crate::this_construct::MAX_CHAIN {
            if !seen.insert(declared) {
                break;
            }
            let Some(&base) = self.checker.get_base_types(declared).first() else {
                break;
            };
            let target = self.checker.get_target_type(base);
            let base_symbol = self.checker.ty(target).symbol;
            if base_symbol.is_nil() {
                break;
            }
            let declaration = self
                .checker
                .sym(base_symbol)
                .declarations
                .iter()
                .copied()
                .find(|declaration| {
                    matches!(
                        declaration.kind(ast),
                        SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
                    )
                });
            // (An abstract class's own `new this(…)` is the pin's TS2511.)
            if let Some(declaration) = declaration.filter(|declaration| {
                !declaration
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::ABSTRACT)
            }) {
                let own = match self.constructs.get(&declaration) {
                    Some(own) => Rc::clone(own),
                    None => {
                        let own: Rc<[(Node, Node)]> = declaration
                            .members(ast)
                            .iter()
                            .filter(|member| {
                                crate::this_construct::is_static_member_run_on_subclasses(
                                    ast, *member,
                                )
                            })
                            .flat_map(|member| {
                                crate::this_construct::this_constructs(ast, member)
                                    .into_iter()
                                    .map(move |site| (member, site))
                            })
                            .collect();
                        self.constructs.insert(declaration, Rc::clone(&own));
                        own
                    }
                };
                sites.extend(own.iter().copied());
            }
            declared = target;
        }
        sites
    }

    /// The static member `member` as a message names it: `C.m`, by its
    /// class's name and its own (`C[…]` of a name of no text of its own).
    fn member_name(&mut self, member: Node) -> String {
        let ast = self.ast;
        let class = self.checker.get_symbol_of_declaration(member.parent(ast));
        let class = self.class_name(class);
        let symbol = self.checker.get_symbol_of_declaration(member);
        if symbol.is_nil() || self.checker.sym(symbol).name.is_internal() {
            return format!("{class}[…]");
        }
        format!("{class}.{}", self.symbol_name(symbol))
    }

    /// The access `node` of the static method `symbol` as a message names
    /// it, from parts of a bounded size (never a nested expression's
    /// text, which nested reads would copy at each level), and whether it
    /// names its receiver: the receiver as written where it is a name,
    /// `this` or `super`, else none (the member alone: the read may choose
    /// the class, `(k ? C : D).m`); the member as written (`.m`, `.#m`,
    /// `["a b"]`), else by the method's name.
    fn access_name(&self, node: Node, symbol: SymbolId) -> (String, bool) {
        let ast = self.ast;
        let receiver = node.expression(ast);
        let receiver = match receiver.kind(ast) {
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword => {
                Some(text_of(&get_text_of_node(ast, receiver)))
            }
            _ => None,
        };
        let member = if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
            format!(".{}", text_of(&get_text_of_node(ast, node.name(ast))))
        } else {
            let key = node.argument_expression(ast);
            match key.kind(ast) {
                _ if is_bounded_key(ast, key) => {
                    format!("[{}]", text_of(&get_text_of_node(ast, key)))
                }
                _ if self.checker.sym(symbol).name.is_internal() => "[…]".to_string(),
                _ => format!(".{}", self.symbol_name(symbol)),
            }
        };
        match receiver {
            Some(receiver) => (format!("{receiver}{member}"), true),
            None => (member.trim_start_matches('.').to_string(), false),
        }
    }

    /// O-158 and O-162: whether the spread expression `expression` is of a
    /// class's `this` type (`Some(false)`, row `this-spread`), or of a
    /// mapped type over the `this` of a class around it that keeps a member
    /// that is not spreadable ([`Self::keeps_unspreadable`]; `Some(true)`,
    /// row `this-mapped-spread`): itself, a union's member or an
    /// intersection's part (at any depth, each type once; the first found
    /// names the row).
    fn holds_this(&mut self, expression: Node) -> Option<bool> {
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(expression)
            .map(|facts| facts.ty)
        else {
            return None;
        };
        self.checker.begin_query();
        let mut this_types: Option<Vec<TypeId>> = None;
        let mut pending = vec![ty];
        let mut seen = FxHashSet::default();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            if self.checker.is_this_type_parameter(ty) {
                return Some(false);
            }
            let data = self.checker.ty(ty);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types().iter().copied());
            } else if data.object_flags.intersects(ObjectFlags::MAPPED) {
                // The `this` types of the classes around the spread, once.
                let this_types =
                    this_types.get_or_insert_with(|| self.enclosing_this_types(expression));
                if self.keeps_unspreadable(ty, this_types) {
                    return Some(true);
                }
            }
        }
        None
    }

    /// The `this` types of the classes around `node`, the nearest first
    /// (a value of a mapped type over an outer class's `this` may reach a
    /// spread in an inner class's member).
    fn enclosing_this_types(&mut self, node: Node) -> Vec<TypeId> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut current = node.parent(ast);
        while current.is_some() {
            if crate::ast::is_class_like(ast, current) {
                let symbol = self.checker.get_symbol_of_declaration(current);
                if symbol.is_some() {
                    let declared = self.checker.get_declared_type_of_symbol(symbol);
                    if let Some(interface) = self.checker.ty(declared).data.as_interface_type() {
                        let this = interface.this_type();
                        if this.is_some() {
                            found.push(this);
                        }
                    }
                }
            }
            current = current.parent(ast);
        }
        found
    }

    /// O-162: whether the mapped type `ty` gives a property, not optional
    /// nor of a type that admits `undefined`, that takes a member of the
    /// instance of a class of the `this` types `this_types` that is not
    /// spreadable: TypeScript's own criterion, `isSpreadableProperty` (a
    /// method or an accessor a class declares), of the instance's member of
    /// the property's name ([`Self::takes_member`]: `Readonly<this>`,
    /// `Pick<this, "m">`, `{ [K in "m"]: this[K] }`, `DeepReadonly<this>`).
    /// The copy JavaScript makes holds the instance's own fields only. Each
    /// type is judged once per class, the smaller of its properties and
    /// the class's members looked up in the other by name, so a spread
    /// costs a record's lookup per class around it.
    fn keeps_unspreadable(&mut self, ty: TypeId, this_types: &[TypeId]) -> bool {
        this_types
            .iter()
            .any(|&this| self.keeps_unspreadable_of(ty, this))
    }

    /// [`Self::keeps_unspreadable`] of the class of one `this` type:
    /// the smaller of the type's properties and the class's members
    /// looked up in the other by name. Recorded per type and `this`.
    fn keeps_unspreadable_of(&mut self, ty: TypeId, this: TypeId) -> bool {
        if let Some(&known) = self.unspreadable.get(&(ty, this)) {
            return known;
        }
        let properties = self.spread_properties(ty);
        let members = self.unspreadable_members(this);
        let pairs: Vec<(TypeId, SymbolId)> = if properties.order.len() <= members.order.len() {
            properties
                .order
                .iter()
                .filter_map(|&(name, property)| {
                    members.by_name.get(&name).map(|&member| (property, member))
                })
                .collect()
        } else {
            members
                .order
                .iter()
                .filter_map(|&(name, member)| {
                    properties
                        .by_name
                        .get(&name)
                        .map(|&property| (property, member))
                })
                .collect()
        };
        let answer = pairs
            .into_iter()
            .any(|(property, member)| self.takes_member(property, this, member));
        self.unspreadable.insert((ty, this), answer);
        answer
    }

    /// The properties of the type `ty` a spread's copy must hold: not
    /// optional, and of a type that admits no `undefined` (one that admits
    /// it holds JavaScript's absent member too: `{ [K in keyof this]:
    /// this[K] | undefined }`). Recorded per type.
    fn spread_properties(&mut self, ty: TypeId) -> Rc<Named<TypeId>> {
        if let Some(known) = self.spread_properties.get(&ty) {
            return Rc::clone(known);
        }
        let mut found = Named::default();
        for property in self.checker.get_properties_of_type(ty).iter().copied() {
            let data = self.checker.sym(property);
            if data.flags.intersects(SymbolFlags::OPTIONAL) {
                continue;
            }
            let name = data.name;
            let property_type = self.checker.get_type_of_symbol(property);
            if !self
                .checker
                .maybe_type_of_kind(property_type, TypeFlags::UNDEFINED)
            {
                found.push(name, property_type);
            }
        }
        let found = Rc::new(found);
        self.spread_properties.insert(ty, Rc::clone(&found));
        found
    }

    /// The members of the instance of the class of the `this` type `this`
    /// that are not spreadable, with their names. Recorded per class.
    fn unspreadable_members(&mut self, this: TypeId) -> Rc<Named<SymbolId>> {
        if let Some(known) = self.unspreadable_members.get(&this) {
            return Rc::clone(known);
        }
        let instance = self.checker.get_constraint_of_type_parameter(this);
        let mut found = Named::default();
        if instance.is_some() {
            for member in self
                .checker
                .get_properties_of_type(instance)
                .iter()
                .copied()
            {
                if !self.checker.is_spreadable_property(member) {
                    found.push(self.checker.sym(member).name, member);
                }
            }
        }
        let found = Rc::new(found);
        self.unspreadable_members.insert(this, Rc::clone(&found));
        found
    }

    /// Whether a property of the type `property` takes the instance's
    /// member `member` (of the class of the `this` type `this`): the type
    /// is over `this` (its instantiation at the instance is another type),
    /// holds there the member's own type ([`Self::holds_type`]: `this[K]`,
    /// a mapping of it, `this[K] | null`; not a copy the checker makes of a
    /// type of another class declared in a body, which it instantiates
    /// though it names no `this`), and the member's type is assignable to
    /// it (or, generic, `(this & T)["m"]`, to its base constraint, which the
    /// checker relates the instance to): the instance, whose member is its
    /// prototype's, may be the value. Of `{ [K in "m"]: this }`, `() =>
    /// this`, the instance cannot be, so the value holds the property as
    /// its own. Recorded per type, `this` and member.
    fn takes_member(&mut self, property: TypeId, this: TypeId, member: SymbolId) -> bool {
        if let Some(&known) = self.takes_member.get(&(property, this, member)) {
            return known;
        }
        let instance = self.checker.get_constraint_of_type_parameter(this);
        let answer = instance.is_some() && {
            let mapper = self.checker.new_type_mapper(&[this], &[instance]);
            let at_instance = self.checker.instantiate_type(property, mapper);
            let member_type = self.checker.get_type_of_symbol(member);
            at_instance != property
                && self.holds_type(at_instance, member_type)
                && (self.checker.is_type_assignable_to(member_type, at_instance) || {
                    let constraint = self.checker.get_base_constraint_or_type(at_instance);
                    constraint != at_instance
                        && self.checker.is_type_assignable_to(member_type, constraint)
                })
        };
        self.takes_member.insert((property, this, member), answer);
        answer
    }

    /// Whether the type `ty` holds the type `target`: is it, or holds it
    /// as a union's member, an intersection's part, an alias's or a
    /// reference's type argument, or in its base constraint (of a generic
    /// type), each type once. Past [`MAX_HELD_STEPS`] types, held (the
    /// fail-safe: the rule's other tests still decide).
    fn holds_type(&mut self, ty: TypeId, target: TypeId) -> bool {
        let mut pending = vec![ty];
        let mut seen = FxHashSet::default();
        while let Some(current) = pending.pop() {
            if current == target {
                return true;
            }
            if !seen.insert(current) {
                continue;
            }
            if seen.len() > MAX_HELD_STEPS {
                return true;
            }
            let data = self.checker.ty(current);
            if let Some(alias) = &data.alias {
                pending.extend(alias.type_arguments.iter().copied());
            }
            let flags = data.flags;
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types().iter().copied());
            } else if data.object_flags.intersects(ObjectFlags::REFERENCE) {
                pending.extend(self.checker.get_type_arguments(current).iter().copied());
            } else if flags.intersects(TypeFlags::INSTANTIABLE) {
                let constraint = self.checker.get_base_constraint_of_type(current);
                if constraint.is_some() {
                    pending.push(constraint);
                }
            }
        }
        false
    }

    /// O-167: whether the class `class`'s base instance has a member of the
    /// name of `member` (an abstract member `class` declares) that a
    /// declaration of no `abstract` defines: the instance JavaScript builds
    /// inherits it from the base's prototype (or the base's constructor
    /// sets the field).
    fn inherits_concrete(&mut self, class: SymbolId, member: SymbolId) -> bool {
        if member.is_nil() {
            return false;
        }
        let ast = self.ast;
        let declared = self.checker.get_declared_type_of_symbol(class);
        let Some(&base) = self.checker.get_base_types(declared).first() else {
            return false;
        };
        let name = self.checker.sym(member).name.clone();
        let inherited = self.checker.get_property_of_type(base, &name);
        !inherited.is_nil()
            && self
                .checker
                .sym(inherited)
                .declarations
                .iter()
                .any(|declaration| {
                    !declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::ABSTRACT)
                })
    }

    /// Whether O-161's walk may ask the checker one more flow query (of
    /// [`FLOW_QUERY_BUDGET`]), counting it.
    fn take_flow_query(&mut self) -> bool {
        match self.flow_queries.checked_sub(1) {
            Some(left) => {
                self.flow_queries = left;
                true
            }
            None => false,
        }
    }

    /// The index in `reduce_stacks` of the stack `below` with the reduce
    /// label `reduce` inside it, interned.
    fn push_reduce(&mut self, below: usize, reduce: FlowNodeId) -> usize {
        if let Some(&known) = self.reduce_stack_ids.get(&(below, reduce)) {
            return known;
        }
        let index = self.reduce_stacks.len();
        self.reduce_stacks.push((reduce, below));
        self.reduce_stack_ids.insert((below, reduce), index);
        index
    }

    /// The class `class` as a message names it: its name, or, of a class
    /// of no name of its own (a class expression's), as the checker writes
    /// the symbol (by the variable that holds it, or `(Anonymous class)`),
    /// never the internal name.
    fn class_name(&mut self, class: SymbolId) -> String {
        if class.is_nil() {
            return "the class".to_string();
        }
        if self.checker.sym(class).name.is_internal() {
            return self.checker.symbol_to_string(class);
        }
        self.symbol_name(class)
    }

    /// The name of `symbol`, as the source writes it.
    fn symbol_name(&self, symbol: SymbolId) -> String {
        text_of(self.ast.names.text(&self.checker.sym(symbol).name))
    }
}

/// The form of a read through `super` that decides which writes the
/// checker matches with it (`isMatchingReference`, Go
/// `checker/flow.go:isMatchingReference`): reads of one form match the
/// same writes, so their walks share answers ([`Rules::reaches_super_write`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Reference {
    /// By the property's name, the checker's accessed name of the access
    /// (`getAccessedPropertyName`: written, `super.s`; a literal,
    /// `super["s"]`; a constant or an enum member, `super[k]` of a `const k
    /// = "s"`, `super[E.s]`): every write of an access of the name.
    Named,
    /// By an identifier of no such name (`super[k]` of a `let k`), whose
    /// own symbol a write's argument matches.
    Argument(SymbolId),
}

/// The [`Reference`] of the read `read`; `None` of another argument (a
/// call, a member of no constant name), whose walk shares no answers.
fn reference_form(checker: &mut Checker<'_>, ast: &Ast, read: Node) -> Option<Reference> {
    if checker.get_accessed_property_name(read).1 {
        return Some(Reference::Named);
    }
    let argument = read.argument_expression(ast);
    if argument.is_some() && argument.kind(ast) == SyntaxKind::Identifier {
        return checker
            .typed_facts()
            .expression(argument)
            .and_then(|facts| facts.symbol)
            .map(Reference::Argument);
    }
    None
}

/// Whether the class `class` itself declares the member `symbol` as a
/// `kind` (a getter of an interface merged with the class, I-345, defines
/// nothing in JavaScript).
fn class_declares(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId, kind: SyntaxKind) -> bool {
    checker.sym(symbol).declarations.iter().any(|declaration| {
        declaration.kind(ast) == kind && crate::ast::is_class_like(ast, declaration.parent(ast))
    })
}

/// Whether a class declares the member `symbol` as an auto-accessor
/// (`accessor x`): a getter and a setter over a storage of its own.
fn class_declares_auto_accessor(checker: &Checker<'_>, ast: &Ast, symbol: SymbolId) -> bool {
    class_declares(checker, ast, symbol, SyntaxKind::PropertyDeclaration)
        && checker.sym(symbol).declarations.iter().any(|declaration| {
            declaration.kind(ast) == SyntaxKind::PropertyDeclaration
                && declaration
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::ACCESSOR)
        })
}

/// O-156, O-159, O-166: what the setter `setter`, not abstract, which its
/// class declares with no getter of its name, hides of the member of that
/// name the class inherits ([`hidden_by_setter`]), with the type it was
/// found on and its symbol; `None` where it hides nothing readable. The
/// criterion of the rule ([`Rules::half_accessor`]) that the lowering
/// shares ([`rejects_setter`]).
fn setter_hides(
    checker: &mut Checker<'_>,
    ast: &Ast,
    setter: Node,
) -> Option<(TypeId, SymbolId, Hidden)> {
    let symbol = checker.get_symbol_of_declaration(setter);
    if symbol.is_nil() {
        return None;
    }
    // An abstract setter defines nothing (JavaScript's class has no
    // property of it), so it hides no getter.
    if class_declares(checker, ast, symbol, SyntaxKind::GetAccessor)
        || !class_declares(checker, ast, symbol, SyntaxKind::SetAccessor)
        || setter
            .modifier_flags(ast)
            .intersects(ModifierFlags::ABSTRACT)
    {
        return None;
    }
    let class = checker.get_symbol_of_declaration(setter.parent(ast));
    if class.is_nil() {
        return None;
    }
    checker.begin_query();
    let is_static = setter.modifier_flags(ast).intersects(ModifierFlags::STATIC);
    let name = checker.sym(symbol).name.clone();
    hidden_by_setter(checker, ast, class, &name, is_static)
}

/// Whether the rule of rows `accessor-half-redefinition`,
/// `setter-over-getter` and `super-write-below-setter` (O-156, O-159,
/// O-166) rejects the setter `setter`: the lowering's refusal of a read of
/// it, or of a write through `super` below it, is that error's.
pub(crate) fn rejects_setter(checker: &mut Checker<'_>, ast: &Ast, setter: Node) -> bool {
    setter_hides(checker, ast, setter).is_some()
}

/// What the setter alone of the name `name` of the class `class`
/// hides, with the type it was found on and its symbol: the nearest
/// member of the name the class inherits (of its base's instance type,
/// or for a static of its base's constructor) that declares a getter,
/// a pair or a getter alone (O-156, O-159), past the abstract members
/// of the classes between that declare none (which define nothing in
/// JavaScript), an abstract getter too (O-159: an abstract pair, which
/// TypeScript reads at its type and JavaScript's class defines no
/// getter of); or, of a static, the nearest concrete member where it is
/// a field (O-166: a read of the class's static gives `undefined`
/// where TypeScript reads the field's type through the base's
/// constructor, or a copy's `this`). `None` where the nearest concrete
/// member is of another kind (an instance's field is the pin's TS2610;
/// a setter alone reads `undefined` in TypeScript's view too), there
/// is none, or a base is no class.
fn hidden_by_setter(
    checker: &mut Checker<'_>,
    ast: &Ast,
    class: SymbolId,
    name: &Name,
    is_static: bool,
) -> Option<(TypeId, SymbolId, Hidden)> {
    let mut class = class;
    // (Each class once: a defence, as the checker gives a class of a
    // cycle of bases, the pin's error, no base.)
    let mut seen = FxHashSet::default();
    while seen.insert(class) {
        let declared = checker.get_declared_type_of_symbol(class);
        if !checker
            .ty(declared)
            .object_flags
            .intersects(ObjectFlags::CLASS)
        {
            return None;
        }
        let base = if is_static {
            let constructor = checker.get_base_constructor_type_of_class(declared);
            if !checker.ty(constructor).flags.intersects(TypeFlags::OBJECT) {
                return None;
            }
            constructor
        } else {
            *checker.get_base_types(declared).first()?
        };
        let inherited = checker.get_property_of_type(base, name);
        if inherited.is_nil() {
            return None;
        }
        let data = checker.sym(inherited);
        let is_abstract = !data.declarations.is_empty()
            && data.declarations.iter().all(|declaration| {
                declaration
                    .modifier_flags(ast)
                    .intersects(ModifierFlags::ABSTRACT)
            });
        let parent = data.parent;
        // (An auto-accessor, `accessor x`, has a getter too.)
        if class_declares(checker, ast, inherited, SyntaxKind::GetAccessor)
            || class_declares_auto_accessor(checker, ast, inherited)
        {
            let hidden = if is_abstract {
                Hidden::AbstractGetter
            } else {
                Hidden::Getter {
                    with_setter: class_declares(checker, ast, inherited, SyntaxKind::SetAccessor)
                        || class_declares_auto_accessor(checker, ast, inherited),
                }
            };
            return Some((base, inherited, hidden));
        }
        if !is_abstract {
            return (is_static
                && class_declares(checker, ast, inherited, SyntaxKind::PropertyDeclaration))
            .then_some((base, inherited, Hidden::Field));
        }
        class = parent;
        if class.is_nil() {
            return None;
        }
    }
    None
}

/// How O-160's comparison of a class with a `new this(…)` above it ends
/// ([`Rules::site_outcome`]).
#[derive(Clone, Copy, Debug)]
enum SiteOutcome {
    /// Its constructor takes the arguments.
    Taken,
    /// Its type arguments are undecided (I-428, the lowering's refusal).
    Undecided,
    /// No instance of it is of the `new`'s type.
    Unsound,
    /// Its constructor does not take them.
    Not(NotTaken),
}

/// The parameter of `not` by its position alone ("at position 2"), where
/// the constructor is a declaration file's.
fn not_taken_position(not: NotTaken) -> String {
    match not {
        NotTaken::Required { position, .. } | NotTaken::Narrower { position, .. } => {
            format!("at position {}", position.saturating_add(1))
        }
        NotTaken::Unresolved => "at its position".to_string(),
    }
}

/// The parameter `parameter` as a message names it: its name (`` `s` ``),
/// or its position where it is a binding pattern, whose text may be of any
/// size (`at position 2`).
fn parameter_name(ast: &Ast, parameter: Node) -> String {
    let name = parameter.name(ast);
    if name.is_some() && name.kind(ast) == SyntaxKind::Identifier {
        return format!("`{}`", text_of(name.text(ast)));
    }
    let position = parameter
        .parent(ast)
        .parameters(ast)
        .iter()
        .position(|candidate| candidate == parameter)
        .map_or(0, |index| index.saturating_add(1));
    format!("at position {position}")
}

/// What a static method's body reads of its own that its call as a value
/// leaves `undefined` ([`reads_this_of_its_own`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThisRead {
    /// `this`.
    This,
    /// `super`, whose call passes `this` (and no `this` of its own).
    Super,
}

impl ThisRead {
    /// The phrase of the lowering's refusal: "which <phrase>".
    pub(crate) fn phrase(self) -> &'static str {
        match self {
            ThisRead::This => "reads `this`",
            ThisRead::Super => "calls through `super`",
        }
    }
}

/// What the function-like `declaration` reads of its own that its call
/// passes: `this`, or (where it reads no `this`) a call through `super`
/// (`super.m()`, a tag, or a read or write of an accessor's property
/// through it, whose getter or setter the call runs with `this`), in its
/// parameters' defaults and body and past arrow functions. A function, a
/// method or a class within has a `this` of its own, but the computed
/// names of a method or a class's members, and a class's `extends`
/// clause, which JavaScript evaluates where they are, read the
/// declaration's. A field read through `super` reads the base, not
/// `this`.
pub(crate) fn reads_this_of_its_own(
    checker: &Checker<'_>,
    ast: &Ast,
    declaration: Node,
) -> Option<ThisRead> {
    let mut pending = Vec::new();
    declaration.for_each_child(ast, |child| {
        pending.push(child);
        false
    });
    let mut reads = None;
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::ThisKeyword => return Some(ThisRead::This),
            SyntaxKind::SuperKeyword => {
                if passes_this_through_super(checker, ast, node) {
                    reads = Some(ThisRead::Super);
                }
                continue;
            }
            // (A constructor is a class's member only, which the class's
            // arm below never walks into.)
            SyntaxKind::FunctionDeclaration | SyntaxKind::FunctionExpression => continue,
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                crate::this_construct::push_computed_name(ast, node, &mut pending);
                continue;
            }
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => {
                for clause in node.heritage_clauses(ast).nodes(ast).iter() {
                    pending.push(clause);
                }
                for member in node.members(ast).iter() {
                    crate::this_construct::push_computed_name(ast, member, &mut pending);
                }
                continue;
            }
            _ => {}
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    reads
}

/// Whether the `super` `node` of a static method passes the method's
/// `this` on: a call through it, a read or write of an accessor's
/// property through it (its getter or setter runs with `this`), or any
/// write through it (JavaScript's `[[Set]]` from the base's prototype
/// writes its receiver's own property, `this`'s, I-344); not a field's or
/// a method's read through it, which reads the base.
fn passes_this_through_super(checker: &Checker<'_>, ast: &Ast, node: Node) -> bool {
    let access = node.parent(ast);
    if !is_super_access(ast, access) || is_called_through(ast, access) {
        return true;
    }
    let mut target = access;
    while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        target = target.parent(ast);
    }
    if crate::ast::is_assignment_target(ast, target) {
        return true;
    }
    let symbol = checker
        .typed_facts()
        .expression(access)
        .and_then(|facts| facts.symbol);
    symbol.is_some_and(|symbol| {
        checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::GET_ACCESSOR | SymbolFlags::SET_ACCESSOR)
    })
}

/// Whether the call `super(…)`, `call`, is where the pin accepts it: in
/// the body of the constructor of a class with an `extends` clause, not
/// in a nested function (past arrow functions too, the pin's TS2337) nor
/// in a parameter's default (TS2336), where the pin's error is its root.
fn is_in_derived_constructor_body(ast: &Ast, call: Node) -> bool {
    let container = get_super_container(ast, call, true);
    if container.is_nil() || container.kind(ast) != SyntaxKind::Constructor {
        return false;
    }
    let mut at = call;
    while at.is_some() && at != container {
        if at.kind(ast) == SyntaxKind::Parameter {
            return false;
        }
        at = at.parent(ast);
    }
    // (`extends null` is the pin's TS17005 at the call.)
    let base = get_class_extends_heritage_element(ast, container.parent(ast));
    base.is_some() && base.expression(ast).kind(ast) != SyntaxKind::NullKeyword
}

/// Whether the key `key` of a computed name or an element access has a
/// text of a bounded size that a message may quote: a literal, a name or
/// an entity name (`Symbol.iterator`), which holds no nested expression
/// whose own message would quote it again.
fn is_bounded_key(ast: &Ast, key: Node) -> bool {
    matches!(
        key.kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
    ) || crate::ast::is_entity_name_expression(ast, key)
}

/// Whether the value of the call `super(…)`, `call`, is used: it is
/// discarded where it is a statement, a `for` loop's initializer or
/// incrementor, `void`'s operand, a comma's left operand, or the right
/// operand of a comma that is discarded in turn (in parentheses, a cast
/// or a `satisfies` too; a `!` reads the value, which Submilli checks,
/// O-42).
pub(crate) fn is_super_call_value_used(ast: &Ast, call: Node) -> bool {
    let mut at = call;
    loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            // (A cast and a `satisfies` keep the value as it is; a `!` reads
            // it, as Submilli checks it, O-42.)
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression => at = parent,
            SyntaxKind::ExpressionStatement | SyntaxKind::VoidExpression => return false,
            SyntaxKind::ForStatement => {
                return parent.initializer(ast) != at && parent.incrementor(ast) != at;
            }
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                if parent.left(ast) == at {
                    return false;
                }
                at = parent;
            }
            _ => return true,
        }
    }
}

/// Whether the call `call` is what a `return` gives (in parentheses too):
/// a constructor's `return` of a `void` is the pin's TS2409, the root.
fn is_returned(ast: &Ast, call: Node) -> bool {
    returning_statement(ast, call).is_some()
}

/// The `return` statement whose value the call `call` is (in parentheses
/// too), whose pin error (TS2409, TS2322) is at the statement.
pub(crate) fn returning_statement(ast: &Ast, call: Node) -> Option<Node> {
    let mut at = call;
    while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = at.parent(ast);
    }
    let parent = at.parent(ast);
    (parent.kind(ast) == SyntaxKind::ReturnStatement).then_some(parent)
}

/// Whether the `new.target` `node` is of a function declaration or a
/// function expression, past arrow functions (`getNewTargetContainer`),
/// and not of a constructor.
fn is_new_target_of_function(ast: &Ast, node: Node) -> bool {
    let container = get_new_target_container(ast, node);
    container.is_some()
        && matches!(
            container.kind(ast),
            SyntaxKind::FunctionDeclaration | SyntaxKind::FunctionExpression
        )
}

/// Whether the `super` `node`, no call's callee, is of an object literal's
/// method or accessor: the container TypeScript reads it by
/// (`checkSuperExpression`: `getSuperContainer` stopping at functions,
/// past arrow functions). A `super(…)` call there is the pin's error.
fn is_object_literal_super(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    if parent.kind(ast) == SyntaxKind::CallExpression && parent.expression(ast) == node {
        return false;
    }
    let mut container = get_super_container(ast, node, true);
    while container.is_some() && container.kind(ast) == SyntaxKind::ArrowFunction {
        container = get_super_container(ast, container, true);
    }
    container.is_some()
        && matches!(
            container.kind(ast),
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
        )
        && container.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
}

/// Whether `node`, a property or an element access, reads through `super`.
pub(crate) fn is_super_access(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) && node.expression(ast).kind(ast) == SyntaxKind::SuperKeyword
}

/// A class member's computed name that the pin names otherwise than
/// JavaScript keys it: `written`, the pin's name, and `key`, JavaScript's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SignedName {
    /// The name as the source writes it (`[+0x10]`).
    pub(crate) source: String,
    pub(crate) written: String,
    pub(crate) key: String,
}

/// The name `name` of a class member where it is a computed name of a
/// signed number literal that the binder names by the operator's text and
/// the number's (`getDeclarationName`, of no parentheses) and JavaScript
/// keys by the value: every `[+n]` (`"+1"`, the key `"1"`) and `[-0]`
/// (`"-0"`, the key `"0"`); any other `[-n]` is JavaScript's key.
pub(crate) fn signed_name_keyed_otherwise(ast: &Ast, name: Node) -> Option<SignedName> {
    if name.kind(ast) != SyntaxKind::ComputedPropertyName {
        return None;
    }
    let expression = name.expression(ast);
    if expression.kind(ast) != SyntaxKind::PrefixUnaryExpression {
        return None;
    }
    let operand = expression.operand(ast);
    if operand.kind(ast) != SyntaxKind::NumericLiteral {
        return None;
    }
    let digits = text_of(operand.text(ast));
    let source = text_of(&get_text_of_node(ast, name));
    match expression.operator(ast) {
        SyntaxKind::PlusToken => Some(SignedName {
            source,
            written: format!("+{digits}"),
            key: digits,
        }),
        SyntaxKind::MinusToken if digits == "0" => Some(SignedName {
            source,
            written: "-0".to_string(),
            key: digits,
        }),
        _ => None,
    }
}

/// Whether the access `node` is called through: the callee of a call (an
/// optional one too) or the tag of a tagged template, in parentheses, a
/// non-null assertion, a cast or an instantiation expression (TypeScript's
/// outer expressions, `skipOuterExpressions`), none of which changes
/// JavaScript's receiver.
fn is_called_through(ast: &Ast, node: Node) -> bool {
    let mut at = node;
    loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::ExpressionWithTypeArguments => at = parent,
            SyntaxKind::CallExpression => return parent.expression(ast) == at,
            SyntaxKind::TaggedTemplateExpression => return parent.tag(ast) == at,
            _ => return false,
        }
    }
}

/// Whether the access `node` is a write's target that the write does not
/// read: any but a logical assignment's (`C.m ??= f`, whose value is the
/// access's where it is defined) and a compound one's.
fn is_written_only(ast: &Ast, node: Node) -> bool {
    if !crate::ast::is_assignment_target(ast, node) {
        return false;
    }
    let mut at = node;
    while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = at.parent(ast);
    }
    let parent = at.parent(ast);
    !(parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.left(ast) == at
        && parent.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken)
}
