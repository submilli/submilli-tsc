//! A class's own properties over the static fields it inherits (INT-067,
//! D-428).
//!
//! JavaScript's write of a static field through a subclass that inherits
//! it (`D.s = 2` of a `class D extends B {}` and `B`'s `static s`, or
//! `this.s = 2` of `D`'s static block) gives the subclass an own property:
//! `D.s` reads it from then on, and so does a subclass of `D` that has
//! none of its own, while `B.s` keeps its own; before the write, `D.s`
//! reads `B.s`, whatever `B.s` holds then. Upstream's contract has each
//! static field as one global of its class, so the lowering gives the
//! subclass two globals of its own, the property's value and whether it is
//! present, behind a static accessor of the subclass (a `StaticShadow`,
//! noted once by one walk of the script before any static is lowered):
//! its getter reads the value where it is present and the chain's
//! otherwise (the nearest class above with an own property of the name,
//! or the field's global), its setter writes the value and that it is
//! present. A read or a write of the field through the subclass, or
//! through a subclass of it, is then the accessor's (`classes`' routes of
//! a static accessor, D-425): its getter's or setter's call, and a
//! compound write both. A class written through no subclass is unchanged.
//!
//! The walk notes a write through a class it can name: by its name (in
//! parentheses or under `!`), or as the `this` of its static block, its
//! static field's initializer, or its static method or accessor (which
//! `receivers` names as the class only where it means it). A `delete` of a
//! static is row `static-field-init`'s (O-08 rejects the optional static
//! field that a `delete`, O-77, needs: STC0116).
//!
//! Two more own properties share the form (INT-074, D-492): over a static
//! accessor a class inherits, which a base's field written through `super`
//! in a static member run on it gives it (`ShadowOver::Accessor`: until
//! one along the chain is present, the accessor's halves run on the class;
//! the `super` write calls a function that defines it); and a class's own
//! static field that redeclares an inherited static and that its class's
//! static initializers may read before its own has run
//! (`ShadowOver::Own`: its value the field's global, present from its
//! initializer on, the inherited static's value read before).
//!
//! The same walk of the script's written accesses answers which static
//! methods a write names (INT-070): each is held in a static field
//! (`is_written_static_method`; a write through `this` or `super` of a
//! static member that lands on a method of a class it runs on, too,
//! INT-074). (An instance's optional method a write may replace is read as
//! its property's value wherever it is called through `?.` or `!`,
//! `own_calls`, I-387: no walk decides it.)

use std::collections::BTreeMap;

use submilli_front_end::StmtId;
use submilli_front_end::typed_ast::{TypedExprKind, TypedFunction, TypedStmtKind};
use submilli_front_end::{
    FieldSig, GenericParameters, Ident, MangledName, MethodSig, Type, TypeKind, TypeSymbol,
};

use super::classes::{ClassMember, ClassMemberKind};
use super::declarations::{ScriptType, ShadowOver, StaticAccessor, StaticShadow};
use super::kept_memory::bytes_of;
use super::script::{Lowerer, Step, Stop};
use super::static_names;
use crate::prelude::{ModifierFlags, Node, SymbolId, SyntaxKind};

/// The role of the temporary that holds the inherited static a field
/// narrows, read before its initializer has run (`#narrowed_<n>`,
/// `Lowerer::checked_inherited_return`).
pub(super) const NARROWED_TEMPORARY: &str = "narrowed";
/// An own property's globals, each with the name a read of it carries:
/// whether it is present, and its value (`Lowerer::lower_own_shadow`,
/// `Lowerer::lower_accessor_shadow`).
#[derive(Clone)]
struct OwnGlobals {
    present: (MangledName, Ident),
    value: (MangledName, Ident),
}

/// The class the class `class` extends, by its mangled name.
fn parent_of(class: &TypeSymbol) -> Option<MangledName> {
    match &class.kind {
        TypeKind::Class {
            extends: Some(extends),
            ..
        } => Some(extends.parent.clone()),
        _ => None,
    }
}

/// What the walk found an own property to be over (`ShadowOver`, before
/// its functions are named).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Under {
    Field,
    Accessor(MangledName),
    Own,
}

/// What one walk of the script's writes found of its classes
/// (`Lowerer::methods_written_on_running_classes`): each class's base of
/// the script, the classes each class is the base of, the classes
/// extending a class, and the nearest static of a name below a class.
#[derive(Default)]
struct RunningWrites {
    bases: rustc_hash::FxHashMap<Node, Option<Node>>,
    children: Option<rustc_hash::FxHashMap<Node, Vec<Node>>>,
    subclasses: rustc_hash::FxHashMap<Node, Vec<Node>>,
    nearest: rustc_hash::FxHashMap<(Node, String, Node), Option<Node>>,
}

/// Whether `declaration` is a static method's of a body.
fn is_static_method_of_a_body(ast: &crate::ast::Ast, declaration: Node) -> bool {
    declaration.kind(ast) == SyntaxKind::MethodDeclaration
        && declaration.body(ast).is_some()
        && declaration
            .modifier_flags(ast)
            .intersects(ModifierFlags::STATIC)
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the static method `member` (its declaration, of a body) of a
    /// class of the script is written somewhere in the script (`C.sm = f`,
    /// through a subclass too): JavaScript's class property is then the
    /// written value from the write on, so the method is held in a static
    /// field of its own (`classes`), its function the field's first
    /// value, which calls, reads and writes reach as a field's. One walk of
    /// the script, the first time it is asked.
    pub(super) fn is_written_static_method(&mut self, member: Node) -> bool {
        if self.written_static_methods.is_none() {
            let ast = self.ast;
            let mut written = rustc_hash::FxHashSet::default();
            let mut walk = RunningWrites::default();
            for node in self.written_accesses() {
                for symbol in self.written_symbols(node) {
                    for &declaration in &self.checker.sym(symbol).declarations {
                        if is_static_method_of_a_body(ast, declaration) {
                            written.insert(declaration);
                        }
                    }
                }
                written.extend(self.methods_written_on_running_classes(node, &mut walk));
            }
            self.written_static_methods = Some(written);
        }
        self.written_static_methods
            .as_ref()
            .is_some_and(|written| written.contains(&member))
    }

    /// The static methods (their declarations of a body) that the write
    /// `node` writes on a class the static method or accessor it is in runs
    /// on, other than the checker's static, where `node` is `this.n` or
    /// `super.n` of one of a class of the script: JavaScript's `[[Set]]`
    /// writes the running class's own property `n` (a method's, which the
    /// write replaces), or creates it over the static it inherits (which a
    /// method below the checker's static is, then read as a field by the
    /// own property, `note_static_shadows`). Through `this`, the classes
    /// extending the member's (its copies run on them, `static_copies`);
    /// through `super`, the member's class too: from each, the nearest
    /// static of the name below the checker's static's class. `walk` keeps
    /// what one walk of the script found of the classes.
    fn methods_written_on_running_classes(
        &mut self,
        node: Node,
        walk: &mut RunningWrites,
    ) -> Vec<Node> {
        let ast = self.ast;
        let receiver = super::classes::skip_parentheses_and_assertions(ast, node.expression(ast));
        let through_super = match receiver.kind(ast) {
            SyntaxKind::ThisKeyword => false,
            SyntaxKind::SuperKeyword => true,
            _ => return Vec::new(),
        };
        let container = crate::ast::get_this_container(ast, receiver, false, false);
        if !matches!(
            container.kind(ast),
            SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
        ) || !container
            .modifier_flags(ast)
            .intersects(ModifierFlags::STATIC)
        {
            return Vec::new();
        }
        let home = container.parent(ast);
        let mut methods = Vec::new();
        for symbol in self.written_symbols(node) {
            let Some(&declaration) = self.checker.sym(symbol).declarations.first() else {
                continue;
            };
            if !declaration
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC)
            {
                continue;
            }
            let Some(name) = self.class_member_name(declaration) else {
                continue;
            };
            let stop = declaration.parent(ast);
            let mut running = self.extending_classes(home, walk);
            if through_super {
                running.push(home);
            }
            for class in running {
                if let Some(nearest) = self.nearest_static_below(class, &name, stop, walk)
                    && is_static_method_of_a_body(ast, nearest)
                {
                    methods.push(nearest);
                }
            }
        }
        methods
    }

    /// The declarations of the classes of the script that extend the class
    /// declared at `class` (not itself), by the checker's base types: a
    /// work list down the classes each class's base is (built once), each
    /// class once.
    fn extending_classes(&mut self, class: Node, walk: &mut RunningWrites) -> Vec<Node> {
        if let Some(found) = walk.subclasses.get(&class) {
            return found.clone();
        }
        if walk.children.is_none() {
            let declarations: Vec<Node> = self
                .library
                .script()
                .map(|script| {
                    script
                        .classes()
                        .map(|script_type| script_type.declaration)
                        .collect()
                })
                .unwrap_or_default();
            let mut children: rustc_hash::FxHashMap<Node, Vec<Node>> =
                rustc_hash::FxHashMap::default();
            for declaration in declarations {
                if let Some(base) = self.script_base(declaration, walk) {
                    children.entry(base).or_default().push(declaration);
                }
            }
            walk.children = Some(children);
        }
        let mut found = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        seen.insert(class);
        let mut pending = vec![class];
        while let Some(next) = pending.pop() {
            let children = walk
                .children
                .as_ref()
                .and_then(|children| children.get(&next))
                .cloned()
                .unwrap_or_default();
            for child in children {
                if seen.insert(child) {
                    found.push(child);
                    pending.push(child);
                }
            }
        }
        walk.subclasses.insert(class, found.clone());
        found
    }

    /// The declaration of the class of the script the class declared at
    /// `class` extends (its checker's base type's), where it is one.
    fn script_base(&mut self, class: Node, walk: &mut RunningWrites) -> Option<Node> {
        if let Some(&base) = walk.bases.get(&class) {
            return base;
        }
        let script = self.library.script()?;
        let symbol = script.of_declaration(class)?.symbol;
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        let base = self
            .checker
            .get_base_types(declared)
            .first()
            .copied()
            .map(|base| self.checker.ty(base).symbol)
            .filter(|symbol| !symbol.is_nil())
            .and_then(|symbol| {
                self.checker
                    .sym(symbol)
                    .declarations
                    .iter()
                    .copied()
                    .find(|declaration| script.of_declaration(*declaration).is_some())
            });
        walk.bases.insert(class, base);
        base
    }

    /// The declaration of the nearest static named `name` from the class
    /// declared at `class` up its chain, below the class declared at
    /// `stop` (`None` where none is, or the chain leaves the script): a
    /// walk up to the first class whose answer is known, each class on the
    /// way given the answer found.
    fn nearest_static_below(
        &mut self,
        class: Node,
        name: &str,
        stop: Node,
        walk: &mut RunningWrites,
    ) -> Option<Node> {
        let ast = self.ast;
        let mut path = Vec::new();
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        let found = loop {
            let Some(current) = next else {
                break None;
            };
            if current == stop || !seen.insert(current) {
                break None;
            }
            let key = (current, name.to_string(), stop);
            if let Some(&known) = walk.nearest.get(&key) {
                break known;
            }
            path.push(current);
            let own = current.members(ast).iter().find(|&member| {
                member.modifier_flags(ast).intersects(ModifierFlags::STATIC)
                    && member.kind(ast) != SyntaxKind::ClassStaticBlockDeclaration
                    && self.class_member_name(member).as_deref() == Some(name)
            });
            if own.is_some() {
                break own;
            }
            next = self.script_base(current, walk);
        };
        for visited in path {
            walk.nearest
                .insert((visited, name.to_string(), stop), found);
        }
        found
    }

    /// The property and element accesses of the script that a write targets
    /// (an assignment, a compound or logical one, `++`, `--`, a pattern's
    /// or a loop's head's target, out of their parentheses), by one walk of
    /// the script.
    fn written_accesses(&self) -> Vec<Node> {
        let ast = self.ast;
        let mut accesses = Vec::new();
        let mut pending: Vec<Node> = self.modules.roots().collect();
        while let Some(node) = pending.pop() {
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
            if !matches!(
                node.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                continue;
            }
            let mut target = node;
            while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                target = target.parent(ast);
            }
            if crate::ast::is_assignment_target(ast, target) {
                accesses.push(node);
            }
        }
        accesses
    }

    /// The members the written access `node` may name: the one the checker
    /// resolved, or, of an element by a key of several names (`C[k] = f` of
    /// a `k: "sm" | "x"`), each name's property of the receiver's type.
    fn written_symbols(&mut self, node: Node) -> Vec<crate::prelude::SymbolId> {
        let ast = self.ast;
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            return vec![symbol];
        }
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return Vec::new();
        }
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let receiver = super::expressions::skip_parentheses(ast, node.expression(ast));
        let (Some(key_ty), Some(receiver_ty)) = (
            self.expression_facts(key).map(|facts| facts.ty),
            self.expression_facts(receiver).map(|facts| facts.ty),
        ) else {
            return Vec::new();
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let mut symbols = Vec::new();
        for literal in self.key_literals(key_ty) {
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(&literal.name));
            if !property.is_nil() {
                symbols.push(property);
            }
        }
        symbols
    }

    /// Notes every class's own properties over the static fields it
    /// inherits, once, by one walk of the script: each static field (of a
    /// class of the chain) written through a class of the script that
    /// inherits it, by its name, its `this` or `super` (module
    /// documentation); with the copies of the statics that read `this`,
    /// which a write through `this` or `super` runs in
    /// (`static_copies`), planned before and keyed after.
    pub(super) fn note_static_shadows(&mut self) {
        let Some(script) = self.library.script() else {
            return;
        };
        if script
            .classes()
            .next()
            .is_none_or(ScriptType::static_shadows_noted)
        {
            return;
        }
        let plan = self.plan_static_copies();
        // The fields written through each class, by its mangled name.
        let mut written: BTreeMap<MangledName, BTreeMap<String, (Type, Under)>> = BTreeMap::new();
        for node in self.written_accesses() {
            for member in self.written_statics(node) {
                let ClassMemberKind::StaticField(name, _) = member.kind else {
                    continue;
                };
                // (A class's own `name` and `length` are not writable: the
                // write throws, `class_own_names`.)
                if super::class_own_names::is_own_of_every_class(name) {
                    continue;
                }
                for (through, ty, under) in self.written_own_properties(node, member) {
                    written
                        .entry(through.mangled_name.clone())
                        .or_default()
                        .insert(name.to_string(), (ty, under));
                }
            }
        }
        // Of a package, each class's own property over every writable
        // static field it lists, which a consumer may write through it
        // (`inherited_statics`, D-756).
        self.plan_listings();
        for script_type in script.classes() {
            let Some(entry) = script_type.built() else {
                continue;
            };
            if self.checker.out_of_work() {
                return;
            }
            for (name, ty) in self.listed_writable_fields(entry) {
                // (The two halves of its accessor, and their functions.)
                self.charge_bytes(bytes_of(&ty).saturating_mul(4));
                written
                    .entry(entry.mangled_name.clone())
                    .or_default()
                    .entry(name)
                    .or_insert((ty, Under::Field));
            }
        }
        // The redeclared static fields its class's code may read before
        // their initializers have run (I-354).
        for script_type in script.classes() {
            let Some(entry) = script_type.built() else {
                continue;
            };
            for (name, ty) in self.early_static_fields(entry) {
                // (JavaScript reads the class's own `name` until then: the
                // field's guard throws.)
                if super::class_own_names::is_own_of_every_class(&name) {
                    continue;
                }
                written
                    .entry(entry.mangled_name.clone())
                    .or_default()
                    .insert(name, (ty, Under::Own));
            }
        }
        for script_type in script.classes() {
            let shadows = match (
                script_type.built(),
                written.remove(&script_type.entry().mangled_name),
            ) {
                (Some(entry), Some(fields)) => shadows_of(entry, fields),
                _ => BTreeMap::new(),
            };
            script_type.note_static_shadows(shadows);
        }
        self.note_static_copies(&plan);
    }

    /// The symbols the modules `roots` export, each alias resolved: the
    /// classes among them are those code that imports the modules may name.
    pub(super) fn symbols_exported_by(
        &mut self,
        roots: &[Node],
    ) -> rustc_hash::FxHashSet<SymbolId> {
        let mut exported = rustc_hash::FxHashSet::default();
        for &root in roots {
            let module = self.checker.get_symbol_of_declaration(root);
            if module.is_nil() {
                continue;
            }
            let exports = self.checker.get_exports_of_module(module);
            for (_, symbol) in self.checker.symbols.entries(exports) {
                let target = self.resolved_alias(symbol);
                if target.is_some() {
                    exported.insert(target);
                }
            }
        }
        exported
    }

    /// The writable static fields that the class `entry` lists though it
    /// inherits them (`plan_listings`), each with its type: of a class of
    /// the tree or of a dependency's, one the dependency's class lists
    /// itself too.
    fn listed_writable_fields(&mut self, entry: &'l TypeSymbol) -> Vec<(String, Type)> {
        let Some(planned) = self.listing_plan.get(&entry.mangled_name) else {
            return Vec::new();
        };
        let members: Vec<ClassMember<'l>> =
            planned.values().map(|planned| planned.member).collect();
        let mut fields = Vec::new();
        for member in members {
            let ty = match member.kind {
                ClassMemberKind::StaticField(_, sig) if !sig.readonly => {
                    submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone())
                }
                ClassMemberKind::StaticAccessor(_, accessor) if self.is_data_property(member) => {
                    let Some(ty) = accessor.getter.clone() else {
                        continue;
                    };
                    ty
                }
                _ => continue,
            };
            fields.push((member.name().to_string(), ty));
        }
        fields
    }

    /// The static fields the class `entry` declares, each with its type,
    /// that redeclare a static of a class it extends and that its static
    /// initializers may read before their own initializer has run
    /// (`static_copies`' `may_run_before_initializer`): JavaScript reads the
    /// inherited static there (I-354).
    fn early_static_fields(&mut self, entry: &'l TypeSymbol) -> Vec<(String, Type)> {
        let TypeKind::Class { static_fields, .. } = &entry.kind else {
            return Vec::new();
        };
        let mut early = Vec::new();
        for (name, sig) in static_fields {
            if !self.may_run_before_initializer(entry, name) {
                continue;
            }
            let Some(inherited) = self.static_above(entry, name) else {
                continue;
            };
            let ty = submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
            if !self.reads_as_field(entry, inherited, name, &ty) {
                continue;
            }
            early.push((name.clone(), ty));
        }
        early
    }

    /// The static that the class `entry`'s own static `name` redeclares: the
    /// nearest class's above that declares one, or the built-in's
    /// constructor's at the root of the chain (`host_statics`).
    fn static_above(&mut self, entry: &'l TypeSymbol, name: &str) -> Option<ClassMember<'l>> {
        let parent = self.parent_class(entry)?;
        self.declared_static_along(parent, name)
            .or_else(|| self.host_static_method_above(entry, name))
    }

    /// The checker's symbol of the static `member` ([`Self::static_above`]).
    fn redeclared_symbol(&mut self, member: ClassMember<'l>) -> Option<SymbolId> {
        member
            .declared_symbol
            .or_else(|| self.static_symbol(member.owner, member.name()))
    }

    /// Whether the static `inherited`, which the class `entry`'s own static
    /// field `name` redeclares, gives a value of the field's type where the
    /// field reads it (TypeScript assigns its type to the field's): a field,
    /// an own property over one, an accessor of a getter, or a method that
    /// reads no `this`; or, of a narrower field (row
    /// `field-redeclaration-narrowing`, O-163, I-422), where the back end
    /// tests a value against the field's type `ty` (`casts`' untested
    /// part, or, as an instance's narrowed field is tested, `field_checks`:
    /// a function by its arity, an interface by its methods, I-581): the
    /// getter checks the inherited value there (`lower_own_shadow`); where
    /// it does not, the field keeps its global, whose guard throws at a read
    /// before the initializer, as it does for every static field. Of an
    /// accessor of no getter, JavaScript reads `undefined` (row
    /// `setter-only-read`); a method that reads `this` read as a value is row
    /// `static-method-value-this`'s (O-157); a generic value would need a
    /// conversion (I-426): the field keeps its global there too.
    fn reads_as_field(
        &mut self,
        entry: &'l TypeSymbol,
        inherited: ClassMember<'l>,
        name: &str,
        ty: &Type,
    ) -> bool {
        match inherited.kind {
            ClassMemberKind::StaticAccessor(_, accessor) if accessor.getter.is_none() => {
                return false;
            }
            ClassMemberKind::StaticMethod(_, sig) => {
                let symbol = self.redeclared_symbol(inherited);
                // (Of a dependency's class, as its declaration says.)
                if sig.reads_this
                    || symbol.is_some_and(|symbol| self.static_method_reads_this(symbol).is_some())
                {
                    return false;
                }
            }
            _ => {}
        }
        // (A generic function's value or a value of a type a type parameter
        // names, which the getter's result would not convert, I-426.)
        let generic = match self.static_value_type(inherited.kind) {
            Ok(Some(ty)) => super::static_copies::is_generic_value(&ty),
            _ => true,
        };
        if generic {
            return false;
        }
        let (Some(field), Some(base)) = (
            self.static_symbol(entry, name),
            self.redeclared_symbol(inherited),
        ) else {
            return false;
        };
        let field_ty = self.checker.get_type_of_symbol(field);
        let base_ty = self.checker.get_type_of_symbol(base);
        self.checker.is_type_assignable_to(base_ty, field_ty)
            || self.untested_part(ty).is_none()
            || super::runtime_tests::is_field_testable(ty)
    }

    /// The message of the check of the inherited static the class
    /// `entry`'s own static field `name` reads before its initializer has
    /// run, `inherited`, where TypeScript does not assign its type to the
    /// field's (O-163, I-422); `None` where it does.
    fn narrowed_static_message(
        &mut self,
        entry: &'l TypeSymbol,
        inherited: ClassMember<'l>,
        name: &str,
    ) -> Option<String> {
        let field = self.static_symbol(entry, name)?;
        let base = self.redeclared_symbol(inherited)?;
        let field_ty = self.checker.get_type_of_symbol(field);
        let base_ty = self.checker.get_type_of_symbol(base);
        if self.checker.is_type_assignable_to(base_ty, field_ty) {
            return None;
        }
        let field_text = self.type_text(field_ty);
        let base_text = self.type_text(base_ty);
        Some(format!(
            "field `{name}` holds a value its declaration does not admit: \
             `{class}.{name}: {field_text}` narrows the inherited `{base_owner}.{name}: {base_text}`, \
             which `{class}.{name}` reads until its initializer has run",
            class = entry.name,
            base_owner = inherited.owner.name,
        ))
    }

    /// The classes the write `node` of the static field `member` gives an
    /// own property, each with the property's type (the field's it
    /// shadows): written through a class that inherits the field by its
    /// name, that class; through `this` of a static member, each class the
    /// member runs on (its own, and where it has copies each class
    /// extending it, `static_copies`) that has no static of the name of
    /// its own and inherits a static field of it, the nearest; through
    /// `super` in a static member, each class it runs on that has no
    /// static of the name of its own (JavaScript's `[[Set]]` from the
    /// base's prototype writes the receiver's own property where the base
    /// has a field), past which the nearest of the name is a field or an
    /// accessor (whose getter's type the property is of, I-352). Each with
    /// what the property is over.
    fn written_own_properties(
        &mut self,
        node: Node,
        member: ClassMember<'l>,
    ) -> Vec<(&'l TypeSymbol, Type, Under)> {
        let ast = self.ast;
        let receiver = super::classes::skip_parentheses_and_assertions(ast, node.expression(ast));
        let name = member.name();
        match receiver.kind(ast) {
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword => {
                let through_super = receiver.kind(ast) == SyntaxKind::SuperKeyword;
                let mut properties = Vec::new();
                for class in self.static_member_runs_on(receiver, member.owner) {
                    let nearest = if through_super {
                        if self.declares_own_static(class, name) {
                            continue;
                        }
                        self.parent_class(class)
                            .and_then(|parent| self.declared_static_along(parent, name))
                    } else {
                        self.declared_static_along(class, name)
                    };
                    let Some(nearest) = nearest else {
                        continue;
                    };
                    if nearest.owner.mangled_name == class.mangled_name {
                        continue;
                    }
                    let is_data = self.is_data_property(nearest);
                    match nearest.kind {
                        // (One a dependency's class lists over a field,
                        // `inherited_statics`.)
                        ClassMemberKind::StaticAccessor(_, accessor) if is_data => {
                            if let Some(ty) = accessor.getter.clone() {
                                properties.push((class, ty, Under::Field));
                            }
                        }
                        ClassMemberKind::StaticField(_, sig) => {
                            let ty = submilli_front_end::ObjectField::widen_optional(
                                sig.optional,
                                sig.ty.clone(),
                            );
                            properties.push((class, ty, Under::Field));
                        }
                        // (Over an accessor of no getter, whose read before
                        // the write JavaScript gives `undefined`, none:
                        // the write is refused, row `setter-only-read`.)
                        // (Nor over an accessor a dependency's class lists.
                        // A defence: it lies below the checker's field only
                        // in a declaration that lacks the class its mark
                        // names, `completed_statics`; the write runs its
                        // setter, or is refused, `dependency_statics`.)
                        ClassMemberKind::StaticAccessor(_, accessor)
                            if through_super && !self.is_dependency_class(nearest.owner) =>
                        {
                            if let Some(ty) = accessor.getter.clone() {
                                let owner = nearest.owner.mangled_name.clone();
                                properties.push((class, ty, Under::Accessor(owner)));
                            }
                        }
                        _ => {}
                    }
                }
                properties
            }
            _ => {
                let ClassMemberKind::StaticField(_, sig) = member.kind else {
                    return Vec::new();
                };
                match self.named_class_extending(receiver, member.owner) {
                    Some(through) if through.mangled_name != member.owner.mangled_name => {
                        let ty = submilli_front_end::ObjectField::widen_optional(
                            sig.optional,
                            sig.ty.clone(),
                        );
                        vec![(through, ty, Under::Field)]
                    }
                    _ => Vec::new(),
                }
            }
        }
    }

    /// The classes of the script that the static member whose `this` or
    /// `super` `receiver` is runs on, where that member is of a class
    /// that is `owner` or extends it (through `super`, of any class): a
    /// static block's or a static field's initializer's, its class; a
    /// static method's or accessor's, its class, and each class extending
    /// it where it has copies (`static_copies`). None elsewhere.
    fn static_member_runs_on(&mut self, receiver: Node, owner: &TypeSymbol) -> Vec<&'l TypeSymbol> {
        let ast = self.ast;
        let container = crate::ast::get_this_container(ast, receiver, false, false);
        let is_static_member = match container.kind(ast) {
            SyntaxKind::ClassStaticBlockDeclaration => true,
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => container
                .modifier_flags(ast)
                .intersects(ModifierFlags::STATIC),
            _ => false,
        };
        if !is_static_member {
            return Vec::new();
        }
        let Some(class) = self
            .library
            .script()
            .and_then(|script| script.of_declaration(container.parent(ast)))
            .and_then(ScriptType::built)
        else {
            return Vec::new();
        };
        let through_super = receiver.kind(ast) == SyntaxKind::SuperKeyword;
        if !through_super && self.class_extending(class, owner).is_none() {
            return Vec::new();
        }
        let mut runs_on = vec![class];
        if self.copied_declarations.contains(&container) {
            runs_on.extend(self.lowered_subclasses(class));
        }
        runs_on
    }

    /// The class `class` extends, where it is a class.
    pub(super) fn parent_class(&mut self, class: &TypeSymbol) -> Option<&'l TypeSymbol> {
        let TypeKind::Class {
            extends: Some(extends),
            ..
        } = &class.kind
        else {
            return None;
        };
        self.library
            .type_by_mangled(&extends.parent)
            .map(|(parent, _)| parent)
    }

    /// Whether the class `class` declares a static named `name` (a field,
    /// a method, an accessor's property; no own property over a field is
    /// noted yet).
    fn declares_own_static(&self, class: &'l TypeSymbol, name: &str) -> bool {
        self.own_static(class, name).is_some()
    }

    /// The static named `name` that the nearest class from `class` up its
    /// chain that declares one declares (an own property over a field is
    /// none: shadows are not noted yet).
    pub(super) fn declared_static_along(
        &mut self,
        class: &'l TypeSymbol,
        name: &str,
    ) -> Option<ClassMember<'l>> {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return None;
            }
            if let Some(own) = self.own_static(entry, name) {
                return Some(own);
            }
            next = self.parent_class(entry);
        }
        None
    }

    /// The members the access `node` may write: the one the checker
    /// resolved, or, of an element by a key of several names (`D[k] = 1`
    /// of a `k: "s" | "t"`), the static each name names along the chain of
    /// the class the receiver names (`class_keys`).
    fn written_statics(&mut self, node: Node) -> Vec<ClassMember<'l>> {
        let ast = self.ast;
        if let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) {
            return self.class_member(symbol).into_iter().collect();
        }
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return Vec::new();
        }
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
            return Vec::new();
        };
        let receiver = super::classes::skip_parentheses_and_assertions(ast, node.expression(ast));
        let Some(class) = self.receiver_class(receiver) else {
            return Vec::new();
        };
        let mut members = Vec::new();
        for literal in self.key_literals(key_ty) {
            if let Some(member) = self.static_field_along(class, &literal.name) {
                members.push(member);
            }
        }
        members
    }

    /// The class of the script that the static receiver `receiver` names:
    /// by its name, or as the `this` of a static member of its own.
    fn receiver_class(&mut self, receiver: Node) -> Option<&'l TypeSymbol> {
        let ast = self.ast;
        if receiver.kind(ast) == SyntaxKind::ThisKeyword {
            let container = crate::ast::get_this_container(ast, receiver, false, false);
            return self
                .library
                .script()?
                .of_declaration(container.parent(ast))?
                .built();
        }
        if receiver.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.expression_facts(receiver)?.symbol?;
        let super::declared::TypeDeclaration::Declared(class, _) = self.type_declaration(symbol)
        else {
            return None;
        };
        matches!(class.kind, TypeKind::Class { .. }).then_some(class)
    }

    /// The static field `name` of the nearest class from `class` up its
    /// chain that declares it.
    fn static_field_along(&mut self, class: &'l TypeSymbol, name: &str) -> Option<ClassMember<'l>> {
        let mut next = Some(class);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(entry) = next.take() {
            if !seen.insert(&entry.mangled_name) {
                return None;
            }
            let TypeKind::Class {
                static_fields,
                extends,
                ..
            } = &entry.kind
            else {
                return None;
            };
            if let Some((name, sig)) = static_fields.get_key_value(name) {
                return Some(ClassMember::new(
                    entry,
                    ClassMemberKind::StaticField(name, sig),
                ));
            }
            next = match extends {
                Some(extends) => self
                    .library
                    .type_by_mangled(&extends.parent)
                    .map(|(parent, _)| parent),
                None => None,
            };
        }
        None
    }

    /// The globals and the accessor's functions of the own properties of
    /// the class `script_type` over static fields (`entry`, the class's
    /// built entry, declared at `statement`), where the walk is (the
    /// class's declaration point, before its static initializers): each
    /// present global set to `false`, its value's global declared (the
    /// getter reads it only once present), the getter and the setter
    /// functions of the tree. Their keys are the class's static methods'
    /// (`lower_class_declaration`).
    pub(super) fn lower_static_shadows(
        &mut self,
        script_type: &'l ScriptType,
        entry: &'l TypeSymbol,
        statement: Node,
    ) -> Step<()> {
        let Some(shadows) = script_type.static_shadows() else {
            return Ok(());
        };
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let class = &entry.mangled_name;
        let class_name = script_type.name();
        for (name, shadow) in shadows {
            let Some(ty) = shadow.accessor.getter.clone() else {
                return Err(Stop::Failed(internal("a static shadow has no getter")));
            };
            let label = format!("{class_name}.{name}");
            self.collect_shapes(&ty);
            // Whether it is present: not yet.
            let absent = self.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean)?;
            let present_ident = Ident {
                name: static_names::label(&label, static_names::PRESENT),
                span,
            };
            let assignment = self.push_stmt(
                TypedStmtKind::AssignGlobal {
                    ident: present_ident.clone(),
                    mangled: shadow.present.clone(),
                    target_ty: Type::Boolean,
                    value: absent,
                },
                span,
            )?;
            self.typed_ast.top_level_statements.push(assignment);
            let value_ident = Ident {
                name: static_names::label(&label, static_names::OWN),
                span,
            };
            // (The class's own field's value is its global, which the field
            // declares.)
            let globals = match shadow.over {
                ShadowOver::Own => vec![(present_ident.clone(), &shadow.present, Type::Boolean)],
                _ => vec![
                    (present_ident.clone(), &shadow.present, Type::Boolean),
                    (value_ident.clone(), &shadow.value, ty.clone()),
                ],
            };
            for (ident, mangled, global_ty) in globals {
                self.typed_ast
                    .rebindable_globals
                    .insert(mangled.clone(), ident.name.clone());
                self.add_global(submilli_front_end::typed_ast::TypedGlobal {
                    name: ident,
                    mangled_name: mangled.clone(),
                    ty: global_ty,
                    kind: submilli_front_end::typed_ast::GlobalKind::Const,
                    doc: None,
                    span,
                });
            }
            // The class's own field: its halves read the inherited static
            // until the initializer has run (I-354).
            if let ShadowOver::Own = shadow.over {
                let own = OwnGlobals {
                    present: (shadow.present.clone(), present_ident.clone()),
                    value: (
                        shadow.value.clone(),
                        Ident {
                            name: label.clone(),
                            span,
                        },
                    ),
                };
                self.lower_own_shadow((script_type, entry, statement), (name, shadow), &own, &ty)?;
                continue;
            }
            // Over an accessor: its halves, which consult the own
            // properties along the chain before the accessor's (I-352).
            if let ShadowOver::Accessor { owner, define } = &shadow.over {
                let own = OwnGlobals {
                    present: (shadow.present.clone(), present_ident.clone()),
                    value: (shadow.value.clone(), value_ident.clone()),
                };
                self.lower_accessor_shadow(
                    (script_type, entry, statement),
                    (name, shadow),
                    (owner, define),
                    &own,
                    &ty,
                )?;
                continue;
            }
            // The getter: the value where it is present, the chain's
            // otherwise.
            let present = self.push_expr(
                TypedExprKind::GlobalRef {
                    mangled: shadow.present.clone(),
                    name: present_ident.clone(),
                },
                span,
                Type::Boolean,
            )?;
            let own = self.push_expr(
                TypedExprKind::GlobalRef {
                    mangled: shadow.value.clone(),
                    name: value_ident.clone(),
                },
                span,
                ty.clone(),
            )?;
            let inherited = self.inherited_static_read(entry, name, &ty, span)?;
            let read = self.push_expr(
                TypedExprKind::Ternary {
                    cond: present,
                    then_: own,
                    else_: inherited,
                },
                span,
                ty.clone(),
            )?;
            let ret = self.push_stmt(TypedStmtKind::Return(Some(read)), span)?;
            let body = self.push_stmt(TypedStmtKind::Block(vec![ret]), span)?;
            self.add_function(TypedFunction {
                name: Ident {
                    name: format!("{class_name}.get {name}"),
                    span,
                },
                mangled_name: shadow.accessor.function(true).clone(),
                generics: GenericParameters::default(),
                params: Vec::new(),
                return_type: ty.clone(),
                type_predicate: None,
                body,
                doc: None,
                span,
            });
            // The setter: the value, then present.
            let param = Ident {
                name: "value".to_string(),
                span,
            };
            let own = OwnGlobals {
                present: (shadow.present.clone(), present_ident),
                value: (shadow.value.clone(), value_ident),
            };
            let stmts = self.defining_statements(&own, &param, &ty, span)?;
            let body = self.push_stmt(TypedStmtKind::Block(stmts), span)?;
            self.push_setter_function(
                format!("{class_name}.set {name}"),
                shadow.accessor.function(false).clone(),
                (&param, &ty),
                body,
                span,
            );
        }
        Ok(())
    }

    /// The statements that write an own property's value, the parameter
    /// `param` of the type `ty` read, then that it is present.
    fn defining_statements(
        &mut self,
        own: &OwnGlobals,
        param: &Ident,
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<Vec<StmtId>> {
        let store = self.store_value(own, param, ty, span)?;
        let yes = self.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)?;
        let mark = self.push_stmt(
            TypedStmtKind::AssignGlobal {
                ident: own.present.1.clone(),
                mangled: own.present.0.clone(),
                target_ty: Type::Boolean,
                value: yes,
            },
            span,
        )?;
        Ok(vec![store, mark])
    }

    /// The statement that writes an own property's value, the parameter
    /// `param` of the type `ty` read.
    fn store_value(
        &mut self,
        own: &OwnGlobals,
        param: &Ident,
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<StmtId> {
        let written = self.push_expr(
            TypedExprKind::LocalRef {
                ident: param.clone(),
                boxed: false,
            },
            span,
            ty.clone(),
        )?;
        self.push_stmt(
            TypedStmtKind::AssignGlobal {
                ident: own.value.1.clone(),
                mangled: own.value.0.clone(),
                target_ty: ty.clone(),
                value: written,
            },
            span,
        )
    }

    /// Pushes a function of the tree of one parameter, `param` of the type
    /// `ty`, and no result (an own property's setter or `define`).
    fn push_setter_function(
        &mut self,
        label: String,
        mangled_name: MangledName,
        (param, ty): (&Ident, &Type),
        body: StmtId,
        span: submilli_front_end::Span,
    ) {
        self.add_function(TypedFunction {
            name: Ident { name: label, span },
            mangled_name,
            generics: GenericParameters::default(),
            params: vec![submilli_front_end::typed_ast::TypedParam {
                name: param.clone(),
                optional: false,
                ty: ty.clone(),
                boxed: false,
                rest: false,
                default: None,
            }],
            return_type: Type::Void,
            type_predicate: None,
            body,
            doc: None,
            span,
        });
    }

    /// The halves of the own property `shadow` of the class `script_type`
    /// (`entry`, declared at `statement`) that is its own static field
    /// (`ShadowOver::Own`), of the globals `own`, of the field's type
    /// `ty`: the getter `if (present) return <field>; return <inherited>;`,
    /// the inherited static the class reads before the field's initializer
    /// has run, converted to the field's type as a function's result is
    /// ([`Self::inherited_static_value`]); the setter the field, then
    /// present.
    fn lower_own_shadow(
        &mut self,
        (script_type, entry, statement): (&'l ScriptType, &'l TypeSymbol, Node),
        (name, shadow): (&str, &StaticShadow),
        own: &OwnGlobals,
        ty: &Type,
    ) -> Step<()> {
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let class = &entry.mangled_name;
        let class_name = script_type.name();
        let present = self.push_expr(
            TypedExprKind::GlobalRef {
                mangled: own.present.0.clone(),
                name: own.present.1.clone(),
            },
            span,
            Type::Boolean,
        )?;
        let field = self.push_expr(
            TypedExprKind::GlobalRef {
                mangled: own.value.0.clone(),
                name: own.value.1.clone(),
            },
            span,
            ty.clone(),
        )?;
        let ret = self.push_stmt(TypedStmtKind::Return(Some(field)), span)?;
        let then_block = self.push_stmt(TypedStmtKind::Block(vec![ret]), span)?;
        let test = self.push_stmt(
            TypedStmtKind::If {
                condition: present,
                then_block,
                else_block: None,
            },
            span,
        )?;
        let inherited = self.inherited_static_value(entry, name, statement)?;
        let returned = self.checked_inherited_return(entry, name, inherited, ty, statement)?;
        let getter = self.push_stmt(TypedStmtKind::Block([vec![test], returned].concat()), span)?;
        self.add_function(TypedFunction {
            name: Ident {
                name: format!("{class_name}.get {name}"),
                span,
            },
            mangled_name: shadow.accessor.function(true).clone(),
            generics: GenericParameters::default(),
            params: Vec::new(),
            return_type: ty.clone(),
            type_predicate: None,
            body: getter,
            doc: None,
            span,
        });
        let param = Ident {
            name: "value".to_string(),
            span,
        };
        // (Before the field's initializer has run, a write over an
        // inherited accessor is JavaScript's `[[Set]]` through the class:
        // the accessor's setter run on it, I-423; over a data property, it
        // defines the class's own.)
        let accessor_owner = self.inherited_accessor_owner(entry, name);
        let body = match accessor_owner {
            Some(owner) => {
                let (along, accessor) = self.accessor_chain(entry, (name, &owner), own, span)?;
                self.accessor_shadow_setter(
                    (class_name, statement),
                    name,
                    (&along, accessor),
                    (own, &param, ty),
                )?
            }
            None => {
                let stmts = self.defining_statements(own, &param, ty, span)?;
                self.push_stmt(TypedStmtKind::Block(stmts), span)?
            }
        };
        self.push_setter_function(
            format!("{class_name}.set {name}"),
            shadow.accessor.function(false).clone(),
            (&param, ty),
            body,
            span,
        );
        Ok(())
    }

    /// The statements that return the inherited static's value
    /// `inherited` from the getter of the class `entry`'s own static field
    /// `name`, of the type `ty`, declared at `statement`: its `return`;
    /// or, where the field narrows the inherited static (O-163, I-422), the
    /// value held, then checked at the field's type (a `Cast` the back end
    /// tests, `reads_as_field`), a value of another type throwing a
    /// `TypeError` that names the field:
    /// `const #narrowed = <inherited>; try { return #narrowed as T; } catch
    /// { throw new TypeError(<message>); }`.
    fn checked_inherited_return(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
        inherited: submilli_front_end::ExprId,
        ty: &Type,
        statement: Node,
    ) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let message = match self.static_above(entry, name) {
            Some(inherited) => self.narrowed_static_message(entry, inherited, name),
            None => None,
        };
        let Some(message) = message else {
            return Ok(vec![
                self.push_stmt(TypedStmtKind::Return(Some(inherited)), span)?,
            ]);
        };
        let held_ty = self.expression_type(inherited)?;
        let held = self.temporary(NARROWED_TEMPORARY, span);
        let hold = self.push_stmt(
            TypedStmtKind::Const {
                name: held.clone(),
                ty: held_ty.clone(),
                value: inherited,
                doc: None,
            },
            span,
        )?;
        let read = self.push_expr(
            TypedExprKind::LocalRef {
                ident: held,
                boxed: false,
            },
            span,
            held_ty,
        )?;
        // (A class within an intersection by its `instanceof`, as an
        // instance's narrowed field, `field_checks`.)
        let tested = match self.static_symbol(entry, name) {
            Some(field) => {
                let field = self.checker.get_type_of_symbol(field);
                self.with_class_tests(field, ty)?
            }
            None => ty.clone(),
        };
        let checked = self.push_expr(
            TypedExprKind::Cast {
                value: read,
                target_ty: ty.clone(),
                check: Some(Box::new(tested)),
            },
            span,
            ty.clone(),
        )?;
        self.externals.narrowed_statics.insert(checked);
        self.record_runtime_type_test(ty, span)?;
        let ret = self.push_stmt(TypedStmtKind::Return(Some(checked)), span)?;
        let body = self.push_stmt(TypedStmtKind::Block(vec![ret]), span)?;
        let thrown = self.throw_type_error(statement.name(ast), message)?;
        let caught = submilli_front_end::TypedCatchClause {
            binding: self.temporary(super::exceptions::CATCH_TEMPORARY, span),
            ty: Type::Unknown,
            body: thrown,
            boxed: false,
            span,
        };
        let attempt = self.push_stmt(
            TypedStmtKind::Try {
                body,
                catches: vec![caught],
                finally: None,
            },
            span,
        )?;
        Ok(vec![hold, attempt])
    }

    /// The value of the static `name` that the class `entry` inherits,
    /// where it reads it before its own field's initializer has run
    /// (I-354), pushed: the nearest class above with an own property of
    /// it, its getter's call; a field, its global; an accessor, its
    /// getter's call run on `entry` (its copy, `static_copies`); a method,
    /// its function (the walk notes only a value TypeScript assigns to the
    /// field's type, `reads_as_field`).
    fn inherited_static_value(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
        statement: Node,
    ) -> Step<submilli_front_end::ExprId> {
        let ast = self.ast;
        let at = statement.name(ast);
        let span = self.span(at)?;
        let Some(inherited) = self.static_above(entry, name) else {
            return Err(Stop::Failed(internal(
                "an own static field redeclares no static of the chain",
            )));
        };
        match inherited.kind {
            ClassMemberKind::StaticField(_, sig) => {
                let ty =
                    submilli_front_end::ObjectField::widen_optional(sig.optional, sig.ty.clone());
                let kind = self.inherited_static_read_kind(entry, name, span)?;
                self.push_expr(kind, span, ty)
            }
            ClassMemberKind::StaticAccessor(property, accessor) => {
                // (An own property over a field, `static_shadows`, too.)
                // A defence: the walk notes no field over an accessor of no
                // getter (`reads_as_field`).
                let Some(ty) = accessor.getter.clone() else {
                    return Err(Stop::Failed(internal(
                        "an own static field is over an accessor of no getter",
                    )));
                };
                let half = super::static_copies::Half::Getter;
                let inherited = inherited.reached_through(entry);
                if let Some(stop) = self.refuse_dependency_half(at, half, inherited, entry) {
                    return Err(stop);
                }
                let mangled = self.called_static_function(inherited, half);
                self.push_expr(
                    TypedExprKind::Call {
                        mangled,
                        args: Vec::new(),
                        type_predicate: None,
                    },
                    span,
                    ty,
                )
            }
            ClassMemberKind::StaticMethod(method, sig) => {
                // A defence: the walk notes no field over a method that
                // reads `this` (`reads_as_field`).
                let declaration = self.redeclared_symbol(inherited);
                if declaration.is_some_and(|symbol| self.static_method_reads_this(symbol).is_some())
                {
                    return Err(Stop::Failed(internal(
                        "an own static field is over a method that reads `this`",
                    )));
                }
                let ty = self
                    .method_type(sig, &BTreeMap::new())
                    .map_err(|limit| Stop::Failed(limit.into_failure(None)))?;
                // (A built-in's constructor's: the function its own name
                // reads, `host_statics`.)
                if !matches!(inherited.owner.kind, TypeKind::Class { .. }) {
                    let function = Ident {
                        name: method.to_string(),
                        span,
                    };
                    let (kind, ty) =
                        self.lower_static_method_value_at(at, inherited.owner, function, Some(ty))?;
                    return self.push_expr(kind, span, ty);
                }
                let mangled = self.static_method_function(inherited.owner, method);
                self.push_expr(
                    TypedExprKind::FunctionRef {
                        mangled,
                        name: Ident {
                            name: format!("{}.{method}", inherited.owner.name),
                            span,
                        },
                    },
                    span,
                    ty,
                )
            }
            // A defence: the chain's statics are static.
            ClassMemberKind::Field(..) | ClassMemberKind::Method(..) => Err(self.refuse_kind(at)),
        }
    }

    /// The halves of the own property `shadow` of the class `script_type`
    /// (`entry`, declared at `statement`) over the static accessor of the
    /// class `owner` it inherits (`ShadowOver::Accessor`), of the globals
    /// `own` and the type `ty`: JavaScript's property, once defined (by a
    /// base's field written through `super` in a static member run on the
    /// class, the function `define`), is a data property of the class,
    /// which a subclass that has none of its own reads and is given one
    /// over by a write; until then, along the chain, the accessor's getter
    /// and setter run on the class (its copies, `static_copies`).
    ///
    /// - The getter: `if (present) return value;` for the class and each
    ///   class between it and `owner` that has such a property, then the
    ///   accessor's getter's call (the walk notes none over an accessor of
    ///   no getter).
    /// - The setter (a write through the class's name or its `this`): the
    ///   value where the class's own is present; defined (the value and
    ///   present) where one along the chain is; the accessor's setter's
    ///   call otherwise (`throw new TypeError(…)` where it has none, as
    ///   JavaScript's write of a property of a getter alone throws).
    /// - `define`: the value, then present.
    fn lower_accessor_shadow(
        &mut self,
        (script_type, entry, statement): (&'l ScriptType, &'l TypeSymbol, Node),
        (name, shadow): (&str, &StaticShadow),
        (owner, define): (&MangledName, &MangledName),
        own: &OwnGlobals,
        ty: &Type,
    ) -> Step<()> {
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let class = &entry.mangled_name;
        let class_name = script_type.name();
        let (along, accessor) = self.accessor_chain(entry, (name, owner), own, span)?;
        let ClassMemberKind::StaticAccessor(_, inherited) = accessor.kind else {
            return Err(Stop::Failed(internal(
                "a static shadow's accessor is no accessor",
            )));
        };
        // A defence: the walk notes none over an accessor of no getter.
        if inherited.getter.is_none() {
            return Err(Stop::Failed(internal(
                "a static shadow is over an accessor of no getter",
            )));
        }
        // The getter.
        let mut body = Vec::with_capacity(along.len().saturating_add(1));
        for property in &along {
            let test = self.read_global(&property.present, Type::Boolean, span)?;
            let read = self.read_global(&property.value, ty.clone(), span)?;
            let ret = self.push_stmt(TypedStmtKind::Return(Some(read)), span)?;
            let then_block = self.push_stmt(TypedStmtKind::Block(vec![ret]), span)?;
            body.push(self.push_stmt(
                TypedStmtKind::If {
                    condition: test,
                    then_block,
                    else_block: None,
                },
                span,
            )?);
        }
        let mangled = self.called_static_function(accessor, super::static_copies::Half::Getter);
        let call = self.push_expr(
            TypedExprKind::Call {
                mangled,
                args: Vec::new(),
                type_predicate: None,
            },
            span,
            ty.clone(),
        )?;
        body.push(self.push_stmt(TypedStmtKind::Return(Some(call)), span)?);
        let getter = self.push_stmt(TypedStmtKind::Block(body), span)?;
        self.add_function(TypedFunction {
            name: Ident {
                name: format!("{class_name}.get {name}"),
                span,
            },
            mangled_name: shadow.accessor.function(true).clone(),
            generics: GenericParameters::default(),
            params: Vec::new(),
            return_type: ty.clone(),
            type_predicate: None,
            body: getter,
            doc: None,
            span,
        });
        // The setter: its own value where present; defined where one along
        // the chain is; the accessor's setter (or a `TypeError`) otherwise.
        let param = Ident {
            name: "value".to_string(),
            span,
        };
        let setter = self.accessor_shadow_setter(
            (class_name, statement),
            name,
            (&along, accessor),
            (own, &param, ty),
        )?;
        self.push_setter_function(
            format!("{class_name}.set {name}"),
            shadow.accessor.function(false).clone(),
            (&param, ty),
            setter,
            span,
        );
        let stmts = self.defining_statements(own, &param, ty, span)?;
        let define_body = self.push_stmt(TypedStmtKind::Block(stmts), span)?;
        self.push_setter_function(
            format!("{class_name}.define {name}"),
            define.clone(),
            (&param, ty),
            define_body,
            span,
        );
        Ok(())
    }

    /// The body of the setter of an own property `name` of the class
    /// `class_name` (declared at `statement`) over the static accessor
    /// `accessor` it inherits, with the own properties `along` the chain
    /// to it (its own first, `accessor_chain`), of the globals `own`, the
    /// parameter `param` of the type `ty`: JavaScript's `[[Set]]` through
    /// the class, its own value where it is present; defined where one
    /// along the chain is (a data property above, which the write gives
    /// the class one over); the accessor's setter run on the class where
    /// none is (`throw new TypeError(…)` where it has none, as JavaScript's
    /// write of a property of a getter alone throws).
    fn accessor_shadow_setter(
        &mut self,
        (class_name, statement): (&str, Node),
        name: &str,
        (along, accessor): (&[OwnGlobals], ClassMember<'l>),
        (own, param, ty): (&OwnGlobals, &Ident, &Type),
    ) -> Step<StmtId> {
        let ast = self.ast;
        let span = self.span(statement.name(ast))?;
        let ClassMemberKind::StaticAccessor(_, inherited) = accessor.kind else {
            return Err(Stop::Failed(internal(
                "a static shadow's accessor is no accessor",
            )));
        };
        let mut body = Vec::with_capacity(along.len().saturating_add(1));
        for (index, property) in along.iter().enumerate() {
            let test = self.read_global(&property.present, Type::Boolean, span)?;
            // (Its own present already: the value alone.)
            let mut stmts = if index == 0 {
                vec![self.store_value(own, param, ty, span)?]
            } else {
                self.defining_statements(own, param, ty, span)?
            };
            stmts.push(self.push_stmt(TypedStmtKind::Return(None), span)?);
            let then_block = self.push_stmt(TypedStmtKind::Block(stmts), span)?;
            body.push(self.push_stmt(
                TypedStmtKind::If {
                    condition: test,
                    then_block,
                    else_block: None,
                },
                span,
            )?);
        }
        if inherited.setter.is_some() {
            let half = super::static_copies::Half::Setter;
            if let Some(runs_on) = accessor.runs_on
                && let Some(stop) =
                    self.refuse_dependency_half(statement.name(ast), half, accessor, runs_on)
            {
                return Err(stop);
            }
            let mangled = self.called_static_function(accessor, half);
            let value = self.push_expr(
                TypedExprKind::LocalRef {
                    ident: param.clone(),
                    boxed: false,
                },
                span,
                ty.clone(),
            )?;
            let call = self.push_expr(
                TypedExprKind::Call {
                    mangled,
                    args: vec![value],
                    type_predicate: None,
                },
                span,
                Type::Void,
            )?;
            body.push(self.push_stmt(TypedStmtKind::Expr(call), span)?);
        } else {
            let message =
                format!("Cannot set property {name} of class {class_name} which has only a getter");
            body.push(self.throw_type_error(statement, message)?);
        }
        self.push_stmt(TypedStmtKind::Block(body), span)
    }

    /// The class whose static accessor `name` a write through the class
    /// `entry` runs before `entry`'s own field is present, where the
    /// nearest static of the name above is one or a class's own property
    /// over one (`ShadowOver::Accessor`, which may be absent); `None` where
    /// it is a data property (a field, a method, or an own property over a
    /// field, present once its class is defined), which the write defines
    /// on `entry`. A walk up the chain, each class once.
    fn inherited_accessor_owner(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
    ) -> Option<MangledName> {
        let mut next = self.parent_class(entry);
        let mut seen = rustc_hash::FxHashSet::default();
        while let Some(class) = next.take() {
            if !seen.insert(&class.mangled_name) {
                return None;
            }
            let shadow = self
                .library
                .script()
                .and_then(|script| script.of_entry(class))
                .and_then(|script_type| script_type.static_shadow(name));
            if let Some((_, shadow)) = shadow {
                return match &shadow.over {
                    ShadowOver::Accessor { owner, .. } => Some(owner.clone()),
                    ShadowOver::Field | ShadowOver::Own => None,
                };
            }
            if let Some(own) = self.own_static(class, name) {
                // (Not a dependency's class's own property over a field.)
                let is_accessor = matches!(own.kind, ClassMemberKind::StaticAccessor(..))
                    && !self.is_data_property(own);
                return is_accessor.then(|| class.mangled_name.clone());
            }
            next = self.parent_class(class);
        }
        None
    }

    /// The own properties along the chain of the class `entry` up to the
    /// class `owner` that declares the static accessor `name` (the class's
    /// own, `own`, first, then each class's between that has one), and that
    /// accessor reached through `entry` (`ClassMember::reached_through`). A
    /// walk up the chain, each class once.
    fn accessor_chain(
        &mut self,
        entry: &'l TypeSymbol,
        (name, owner): (&str, &MangledName),
        own: &OwnGlobals,
        span: submilli_front_end::Span,
    ) -> Step<(Vec<OwnGlobals>, ClassMember<'l>)> {
        let mut along = vec![own.clone()];
        let mut next = parent_of(entry);
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let Some(mangled) = next.take() else {
                return Err(Stop::Failed(internal(
                    "a static shadow's accessor is declared by no class of the chain",
                )));
            };
            if !seen.insert(mangled.clone()) {
                return Err(Stop::Failed(internal("a static shadow's chain is a cycle")));
            }
            let Some((class, _)) = self.library.type_by_mangled(&mangled) else {
                return Err(Stop::Failed(internal(
                    "a static shadow's chain names no class",
                )));
            };
            let script_type = self
                .library
                .script()
                .and_then(|script| script.of_entry(class));
            if mangled == *owner {
                // (Its declared accessor, past an own property over it.)
                let accessor = match script_type {
                    Some(script_type) => {
                        script_type.static_accessor(name).map(|(name, accessor)| {
                            ClassMember::new(class, ClassMemberKind::StaticAccessor(name, accessor))
                        })
                    }
                    None => self
                        .own_static(class, name)
                        .filter(|own| matches!(own.kind, ClassMemberKind::StaticAccessor(..))),
                };
                let Some(accessor) = accessor else {
                    return Err(Stop::Failed(internal(
                        "a static shadow's accessor is no static accessor",
                    )));
                };
                return Ok((along, accessor.reached_through(entry)));
            }
            if let Some((_, above)) =
                script_type.and_then(|script_type| script_type.static_shadow(name))
            {
                let label = format!("{}.{name}", class.name);
                along.push(OwnGlobals {
                    present: (
                        above.present.clone(),
                        Ident {
                            name: static_names::label(&label, static_names::PRESENT),
                            span,
                        },
                    ),
                    value: (
                        above.value.clone(),
                        Ident {
                            name: static_names::label(&label, static_names::OWN),
                            span,
                        },
                    ),
                });
            }
            next = parent_of(class);
        }
    }

    /// The read of the global `global` (its mangled name and the name the
    /// read carries), of the type `ty`.
    fn read_global(
        &mut self,
        global: &(MangledName, Ident),
        ty: Type,
        span: submilli_front_end::Span,
    ) -> Step<submilli_front_end::ExprId> {
        self.push_expr(
            TypedExprKind::GlobalRef {
                mangled: global.0.clone(),
                name: global.1.clone(),
            },
            span,
            ty,
        )
    }

    /// The read of the static field `name` of the type `ty` that the class
    /// `entry` inherits, where the class has no own property of it: the
    /// getter's call of the nearest class above with one, or the field's
    /// global.
    fn inherited_static_read(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<submilli_front_end::ExprId> {
        let kind = self.inherited_static_read_kind(entry, name, span)?;
        self.push_expr(kind, span, ty.clone())
    }

    /// The read of [`Self::inherited_static_read`], not yet pushed: also
    /// `super.s` of a static member of `entry` (`inheritance`).
    pub(super) fn inherited_static_read_kind(
        &mut self,
        entry: &'l TypeSymbol,
        name: &str,
        span: submilli_front_end::Span,
    ) -> Step<TypedExprKind> {
        let mut next = match &entry.kind {
            TypeKind::Class { extends, .. } => {
                extends.as_ref().map(|extends| extends.parent.clone())
            }
            _ => None,
        };
        let mut seen = std::collections::BTreeSet::new();
        while let Some(mangled) = next.take() {
            if !seen.insert(mangled.clone()) {
                break;
            }
            let Some((class, _)) = self.library.type_by_mangled(&mangled) else {
                break;
            };
            if let Some((_, shadow)) = self
                .library
                .script()
                .and_then(|script| script.of_entry(class))
                .and_then(|script_type| script_type.static_shadow(name))
            {
                let mangled = shadow.accessor.function(true).clone();
                return Ok(TypedExprKind::Call {
                    mangled,
                    args: Vec::new(),
                    type_predicate: None,
                });
            }
            // One a dependency's class lists over the field.
            if self.is_dependency_class(class)
                && let Some(own) = self.own_static(class, name)
                && matches!(own.kind, ClassMemberKind::StaticAccessor(..))
            {
                let mangled = self.called_static_function(
                    own.reached_through(entry),
                    super::static_copies::Half::Getter,
                );
                return Ok(TypedExprKind::Call {
                    mangled,
                    args: Vec::new(),
                    type_predicate: None,
                });
            }
            let TypeKind::Class {
                static_fields,
                extends,
                ..
            } = &class.kind
            else {
                break;
            };
            if static_fields.contains_key(name) {
                let mangled = submilli_front_end::mangle::static_member(&class.mangled_name, name);
                // A dependency's class's field is the global its package
                // exports, an external value of the tree (D-722).
                if !self.is_own_mangled(&class.mangled_name) {
                    self.externals.values.insert(mangled.clone());
                }
                return Ok(TypedExprKind::GlobalRef {
                    mangled,
                    name: Ident {
                        name: format!("{}.{name}", class.name),
                        span,
                    },
                });
            }
            next = extends.as_ref().map(|extends| extends.parent.clone());
        }
        Err(Stop::Failed(internal(
            "a static shadow's field is declared by no class of the chain",
        )))
    }
}

impl Lowerer<'_, '_> {
    /// The function of the tree the static method `name` of the class
    /// `owner` is: `<class>#static#<name>` (upstream's
    /// `mangle::static_member`), with a mark after it for a held one, whose
    /// field's global has that name.
    pub(super) fn static_method_function(&self, owner: &TypeSymbol, name: &str) -> MangledName {
        let held = self
            .library
            .script()
            .and_then(|script| script.of_entry(owner))
            .is_some_and(|script_type| script_type.is_held_static(name));
        let marks: &[&str] = if held { &[static_names::HELD] } else { &[] };
        static_names::marked(&owner.mangled_name, name, marks)
    }
}

/// The own properties of the class `entry` over the static fields `fields`
/// (by name, each of its type), each with its accessor's functions and its
/// globals (`static_names`).
fn shadows_of(
    entry: &TypeSymbol,
    fields: BTreeMap<String, (Type, Under)>,
) -> BTreeMap<String, StaticShadow> {
    let TypeKind::Class { static_fields, .. } = &entry.kind else {
        return BTreeMap::new();
    };
    let class = &entry.mangled_name;
    fields
        .into_iter()
        .map(|(name, (ty, under))| {
            let marked = |marks: &[&str]| static_names::marked(class, &name, marks);
            let functions = [true, false]
                .map(|is_getter| marked(&[static_names::OWN, static_names::half(is_getter)]));
            // (The class's own field's value is its global.)
            let value = match under {
                Under::Own => marked(&[]),
                _ => marked(&[static_names::OWN]),
            };
            let present = marked(&[static_names::PRESENT]);
            let over = match under {
                Under::Field => ShadowOver::Field,
                Under::Own => ShadowOver::Own,
                // (The defining function ends with the setter's mark, by
                // which the validator knows a setter's call.)
                Under::Accessor(owner) => ShadowOver::Accessor {
                    owner,
                    define: marked(&[
                        static_names::OWN,
                        static_names::DEFINE,
                        static_names::half(false),
                    ]),
                },
            };
            let shadow = StaticShadow {
                accessor: StaticAccessor {
                    getter: Some(ty.clone()),
                    setter: Some(ty),
                    functions,
                    private_name: static_fields.get(&name).is_some_and(|sig| sig.private_name),
                    reads_this: [false; 2],
                    inherited_from: None,
                },
                value,
                present,
                over,
            };
            (name, shadow)
        })
        .collect()
}

/// An internal failure of the lowering of a static's own property.
fn internal(message: &str) -> submilli_front_end::compiler_error::CompilerFailure {
    submilli_front_end::compiler_error::CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}
