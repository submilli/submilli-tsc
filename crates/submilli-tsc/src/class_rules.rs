//! The class forms TypeScript types otherwise than JavaScript runs them
//! (the operator's O-152 to O-158, D-430; INT-068): seven rules of the
//! layer after the check (D-231), which only add their errors (STC0037) in
//! `submilli` mode, each with its repair, and the readings of those forms
//! that the lowering shares with them (it refuses each form the rules
//! reject, and the rule's error covers that refusal, INT-026).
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
//! - **O-156**, row `accessor-half-redefinition`: a setter a class
//!   declares alone, not abstract, where the member of its name it
//!   inherits past abstract members is a getter and setter pair (an
//!   instance's or a static's): a read through the base's type, or through
//!   `super`, gives `undefined` at the getter's type. (Over a getter alone,
//!   row `setter-over-getter`, `Proposed`.)
//! - **O-157**, row `static-method-value-this`: a static method whose body
//!   reads `this` or calls through `super` ([`reads_this_of_its_own`]),
//!   read as a value (an access, or an object binding pattern's element):
//!   its call as a value runs it with `this` `undefined`.
//! - **O-158**, row `this-spread`: a spread of a value of a class's `this`
//!   type into an object literal, which TypeScript types as `this` and
//!   JavaScript copies as a plain object of the instance's own fields.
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

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{Diagnostic, Severity};

use crate::ast::Ast;
use crate::prelude::{
    CheckMode, Checker, ModifierFlags, Name, Node, ObjectFlags, SymbolFlags, SymbolId, SyntaxKind,
    TypeFlags, TypeId, get_class_extends_heritage_element, get_new_target_container,
    get_super_container,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};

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
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            rules.findings(node, &mut |at, finding| {
                found.push((
                    get_token_pos_of_node(ast, at, root, false),
                    at.end(ast),
                    finding,
                ));
            });
        }
        found.sort_by_key(|(start, end, _)| (*start, *end));
        for (start, end, finding) in found {
            let (message, help) = finding.message();
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                span: files.span(root, start, end)?,
                message,
                help: vec![help],
                notes: Vec::new(),
            });
        }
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
    /// O-156: the setter `name` hides the getter of its name that `base`
    /// declares, of the type `getter`; `access` reads the base's
    /// (`.g`, `["g"]`, `[k]`).
    HalfAccessor {
        name: String,
        access: String,
        base: String,
        getter: String,
        is_static: bool,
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
    /// O-158: a spread of `this`.
    ThisSpread,
}

impl Finding {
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
            } => {
                let modifier = if *is_static { "static " } else { "" };
                (
                    format!(
                        "the setter `{name}` hides the getter `{name}` of `{base}`: a read of `{name}` gives `undefined`"
                    ),
                    format!(
                        "declare the getter too: `{modifier}override get {name}(): {getter} {{ return super{access}; }}`"
                    ),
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
            Finding::ThisSpread => (
                "a spread of `this` copies its own fields only, not its class's methods".to_string(),
                "copy the fields by name, or spread a value typed by an interface of the fields"
                    .to_string(),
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
            }
            SyntaxKind::BindingElement
                if node.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern =>
            {
                if let Some(finding) = self.static_method_bound(node) {
                    report(node, finding);
                }
            }
            SyntaxKind::SpreadAssignment if self.holds_this(node.expression(ast)) => {
                report(node, Finding::ThisSpread);
            }
            _ => {}
        }
    }

    /// Whether a class (a declaration or an expression) declares the
    /// member `symbol` by a declaration of the kind `kind` (a getter, a
    /// setter): its symbol's flags count an interface's merged with the
    /// class too, which defines nothing (I-345).
    fn class_declares(&self, symbol: SymbolId, kind: SyntaxKind) -> bool {
        let ast = self.ast;
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .any(|declaration| {
                declaration.kind(ast) == kind
                    && crate::ast::is_class_like(ast, declaration.parent(ast))
            })
    }

    /// O-156: the setter `setter`, which its class declares with no getter
    /// of its name, where the member of that name the class inherits (from
    /// its base's instance type, or for a static from its base's
    /// constructor) has a getter.
    fn half_accessor(&mut self, setter: Node) -> Option<Finding> {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(setter);
        if symbol.is_nil() {
            return None;
        }
        // A getter of an interface merged with the class (I-345) defines
        // nothing either: only the class's own declarations count.
        // An abstract setter defines nothing (JavaScript's class has no
        // property of it), so it hides no getter.
        if self.class_declares(symbol, SyntaxKind::GetAccessor)
            || !self.class_declares(symbol, SyntaxKind::SetAccessor)
            || setter
                .modifier_flags(ast)
                .intersects(ModifierFlags::ABSTRACT)
        {
            return None;
        }
        let class = self.checker.get_symbol_of_declaration(setter.parent(ast));
        if class.is_nil() {
            return None;
        }
        self.checker.begin_query();
        let is_static = setter.modifier_flags(ast).intersects(ModifierFlags::STATIC);
        let name = self.checker.sym(symbol).name.clone();
        let (base, inherited) = self.inherited_past_abstract(class, &name, is_static)?;
        // A pair: the getter and the setter (the approved form; a setter
        // over a getter alone is row `setter-over-getter`'s, `Proposed`).
        if !self.class_declares(inherited, SyntaxKind::GetAccessor)
            || !self.class_declares(inherited, SyntaxKind::SetAccessor)
        {
            return None;
        }
        let getter = self.checker.get_type_of_symbol(inherited);
        let getter = self.checker.type_to_string(getter);
        // The class that declares the pair; one of no name of its own (a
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
        })
    }

    /// The member `name` that the class `class` inherits (of its base's
    /// instance type, or for a static of its base's constructor), past
    /// the abstract members of the classes between, which define nothing
    /// in JavaScript; with the type it was found on. `None` where there is
    /// none, or a base is no class.
    fn inherited_past_abstract(
        &mut self,
        class: SymbolId,
        name: &Name,
        is_static: bool,
    ) -> Option<(TypeId, SymbolId)> {
        let ast = self.ast;
        let mut class = class;
        // (Each class once: a defence, as the checker gives a class of a
        // cycle of bases, the pin's error, no base.)
        let mut seen = FxHashSet::default();
        while seen.insert(class) {
            let declared = self.checker.get_declared_type_of_symbol(class);
            if !self
                .checker
                .ty(declared)
                .object_flags
                .intersects(ObjectFlags::CLASS)
            {
                return None;
            }
            let base = if is_static {
                let constructor = self.checker.get_base_constructor_type_of_class(declared);
                if !self
                    .checker
                    .ty(constructor)
                    .flags
                    .intersects(TypeFlags::OBJECT)
                {
                    return None;
                }
                constructor
            } else {
                *self.checker.get_base_types(declared).first()?
            };
            let inherited = self.checker.get_property_of_type(base, name);
            if inherited.is_nil() {
                return None;
            }
            let data = self.checker.sym(inherited);
            let is_abstract = !data.declarations.is_empty()
                && data.declarations.iter().all(|declaration| {
                    declaration
                        .modifier_flags(ast)
                        .intersects(ModifierFlags::ABSTRACT)
                });
            if !is_abstract {
                return Some((base, inherited));
            }
            class = data.parent;
            if class.is_nil() {
                return None;
            }
        }
        None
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

    /// O-158: whether the spread expression `expression` is of a class's
    /// `this` type: itself, a union's member or an intersection's part (at
    /// any depth, each type once). A mapped type over `this` is no spread
    /// of `this` (row `this-mapped-spread`, `Proposed`).
    fn holds_this(&mut self, expression: Node) -> bool {
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(expression)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let mut pending = vec![ty];
        let mut seen = FxHashSet::default();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            if self.checker.is_this_type_parameter(ty) {
                return true;
            }
            let data = self.checker.ty(ty);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types().iter().copied());
            }
        }
        false
    }

    /// The name of `symbol`, as the source writes it.
    fn symbol_name(&self, symbol: SymbolId) -> String {
        text_of(self.ast.names.text(&self.checker.sym(symbol).name))
    }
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
                push_computed_name(ast, node, &mut pending);
                continue;
            }
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => {
                for clause in node.heritage_clauses(ast).nodes(ast).iter() {
                    pending.push(clause);
                }
                for member in node.members(ast).iter() {
                    push_computed_name(ast, member, &mut pending);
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

/// Pushes the computed name of the member `member` (`[e]`) on `pending`.
fn push_computed_name(ast: &Ast, member: Node, pending: &mut Vec<Node>) {
    let name = member.name(ast);
    if name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName {
        pending.push(name);
    }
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
