//! The named types of the global scope as the contract refers to them
//! (INT-005): an interface (`InterfaceRef`) or a class (`ClassRef`) by its
//! mangled name with its type arguments, an enum and its members
//! (`NumberEnum`, `StringEnum`), and an alias that names a type (`Alias`,
//! with the type it stands for; `AliasRef` where its body names itself, or
//! where a utility type stays generic).
//!
//! What a name stands for is its declaration's (`declared`): nothing is
//! asked of an interface's or a class's members here, so a reference costs
//! its own type arguments (I-097). A type the script declares is an entry
//! of the script's package (`declarations`; a `class`, `classes`); one
//! whose statement is refused is the root of the error of a type that
//! names it, which has none of its own.

use submilli_front_end::compiler_limits::MAX_TYPE_DEPTH;
use submilli_front_end::type_size::measure;
use submilli_front_end::types::{EnumValue, LiteralF64};
use submilli_front_end::{Package, Type, TypeKind, TypeSymbol, mangle};

use super::declared::TypeDeclaration;
use super::script::Lowerer;
use super::types::{Cause, Lowered, NotLowered, Outside, Walk};
use crate::prelude::{
    LiteralValue, Node, ObjectFlags, SymbolId, SyntaxKind, TypeAlias, TypeData, TypeFlags, TypeId,
};
use crate::sources::literal_text;

/// The prelude's utility types, which upstream evaluates itself
/// (`typechecker/infer/utility_types.rs`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Utility {
    /// `Partial`, `Required`, `Readonly`, `Pick`, `Omit`: an object or a
    /// union they give is labelled with the application.
    Labelled,
    /// `Exclude`, `Extract`, `NonNullable`, `Parameters`, `ReturnType`,
    /// `NoInfer`, `FlatArray` and the string mappings: what they give is
    /// bare.
    Bare,
}

impl Utility {
    /// The utility type that the alias `entry` of `package` is.
    fn of(entry: &TypeSymbol, package: &str) -> Option<Self> {
        if package != mangle::PRELUDE_PACKAGE {
            return None;
        }
        let name = entry
            .mangled_name
            .as_str()
            .strip_prefix(mangle::PRELUDE_PACKAGE)?
            .strip_prefix(mangle::SEP)?;
        match name {
            name if Labelled::of(name).is_some() => Some(Self::Labelled),
            "Exclude" | "Extract" | "NonNullable" | "Parameters" | "ReturnType" | "NoInfer"
            | "FlatArray" | "Uppercase" | "Lowercase" | "Capitalize" | "Uncapitalize" => {
                Some(Self::Bare)
            }
            _ => None,
        }
    }
}

/// How many places the application of a utility may have, written out as a
/// tree (`Lowerer::expanded_size`), for [`Lowerer::utility_view`] to ask the checker
/// of its views: a chain of a hundred nested utilities has a hundred, an
/// alias applied twice in each of fourteen nested aliases sixteen thousand
/// (about a tenth of a second of the checker's relation on this machine).
const MAX_VIEW_EXPANSION: u64 = 1 << 14;

/// How many members [`Lowerer::utility_view`] names in a view it makes of
/// the members TypeScript knows a mapped type has: each read of a member
/// writes the view out.
const MAX_KNOWN_MEMBERS: usize = 64;

/// How many parts the tree may write a view of a primitive or an object of
/// its members in, where the utility at the bounds is a view too. (Each
/// utility of a chain writes the members of `String` again, about 200
/// parts, and each read writes the whole view; past some twenty its
/// lowering meets the contract's limit of a type.)
const MAX_WRITTEN_VIEW: u64 = 1 << 10;

/// The utilities a chain of mapped types that keep the values of the
/// members goes through (`Lowerer::maps_to_own_values`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keeping {
    /// Those that keep every member under its own name.
    Every,
    /// Those that leave members out or give them other names too.
    Some,
}

/// The types of the members of the object type `t` the relation reads: its
/// properties', its call and construct signatures' type parameters, `this`
/// parameters, parameters, returns and type predicates, its index
/// signatures'.
fn member_types(checker: &mut crate::prelude::Checker<'_>, t: TypeId) -> Vec<TypeId> {
    let mut types = Vec::new();
    for property in checker.get_properties_of_type(t).to_vec() {
        types.push(checker.get_type_of_symbol(property));
    }
    for kind in [
        crate::prelude::SignatureKind::CALL,
        crate::prelude::SignatureKind::CONSTRUCT,
    ] {
        for signature in checker.get_signatures_of_type(t, kind).to_vec() {
            // (A generic signature's type parameters, related by their
            // constraints.)
            types.extend(checker.sig(signature).type_parameters.iter().copied());
            let count = checker.get_parameter_count(signature);
            for position in 0..count {
                types.push(checker.get_type_at_position(signature, position));
            }
            types.push(checker.get_return_type_of_signature(signature));
            let this = checker.get_this_type_of_signature(signature);
            if this.is_some() {
                types.push(this);
            }
            let predicate = checker.get_type_predicate_of_signature(signature);
            if predicate.is_some() {
                let predicate = checker.pred(predicate).t;
                if predicate.is_some() {
                    types.push(predicate);
                }
            }
        }
    }
    for info in checker.get_index_infos_of_type(t).to_vec() {
        types.push(checker.index_info(info).value_type);
    }
    types
}

/// How deep [`Lowerer::read_application_at`] reads the utilities nested in an
/// application: the pin's instantiation depth, past which the checker
/// instantiates nothing either.
const MAX_READ_DEPTH: u32 = 100;

/// The prelude's utility types that map an object's properties one by one,
/// which a type labels with their application (`Utility::Labelled`), and
/// by which the views read their applications; the validator takes one
/// over a generic value as one (`validate`'s `is_labelled_utility`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Labelled {
    Partial,
    Required,
    Readonly,
    Pick,
    Omit,
}

impl Labelled {
    /// Every labelled utility.
    pub(super) const ALL: [Self; 5] = [
        Self::Partial,
        Self::Required,
        Self::Readonly,
        Self::Pick,
        Self::Omit,
    ];

    /// The name of the prelude's alias.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Partial => "Partial",
            Self::Required => "Required",
            Self::Readonly => "Readonly",
            Self::Pick => "Pick",
            Self::Omit => "Omit",
        }
    }

    /// The labelled utility the prelude's alias `name` is.
    fn of(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|labelled| labelled.name() == name)
    }
}

/// The prelude's string mappings (`Uppercase<T>`, …), by the name of the
/// checker's intrinsic alias.
const STRING_MAPPINGS: [&str; 4] = ["Uppercase", "Lowercase", "Capitalize", "Uncapitalize"];

impl<'l> Lowerer<'l, '_> {
    /// The back-edge that `t` is where an alias of the global scope names
    /// it and the alias's body is being lowered around it: the contract's
    /// `AliasRef`, which upstream writes where an alias's body names the
    /// alias. There are two such places. The same application met inside
    /// itself (the type is being lowered: `List` in `List`, `Partial<Tree>`
    /// in the `Tree` it maps, two aliases that name each other) ends
    /// there. And an alias met inside its own body at other type
    /// arguments ends where the declarations lead back to it: its own
    /// holds a reference to itself (`Grow<T[]>` in `Grow<T>`), or names
    /// an alias whose declaration does (`GX<A>` of a `GY<A[]>` of a
    /// `GX<B[]>`), which is where upstream writes the reference;
    /// any other alias met inside itself is there through a type argument
    /// (`Pair<Pair<number>>`, a utility type in the type it maps) and is
    /// written out. A utility type's declaration is its own marker in the
    /// prelude, which is no reference of this kind.
    pub(super) fn alias_back_edge(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Result<Option<Type>, NotLowered> {
        if walk.aliases.is_empty() {
            return Ok(None);
        }
        let Some(alias) = self.alias_of(t) else {
            return Ok(None);
        };
        let around = walk
            .aliases
            .iter()
            .position(|active| *active == alias.symbol);
        let same_application = walk.is_active(t);
        if around.is_none() && !same_application {
            return Ok(None);
        }
        let TypeDeclaration::Declared(entry, package) = self.type_declaration(alias.symbol) else {
            return Ok(None);
        };
        if !matches!(entry.kind, TypeKind::Alias { .. }) {
            return Ok(None);
        }
        let utility = Utility::of(entry, package);
        // An alias of a function's block that lifts its type parameters is
        // written without its label (`lower_aliased_type`): like a utility
        // type, it refers to itself through a synthesized alias.
        let synthesized = utility.is_some() || self.is_lifted_alias(entry);
        let names_itself = around.is_some() && !synthesized && self.is_recursive_alias(entry);
        if !same_application && !names_itself {
            return Ok(None);
        }
        // What is lowered inside the alias's body holds this reference
        // and is that place's. (An application is lowered inside its
        // alias, label and body, so the alias is around wherever the
        // application is; with none around, nothing above is kept.)
        walk.note_back_edge(around.unwrap_or(0));
        self.charge_nodes(walk, 1)?;
        // A utility type applied inside its own argument's definition
        // (`Partial<Tree>` in the `Tree` it maps, SUB-2154) refers to the
        // alias synthesized for the application, whose body is the
        // application's type: upstream's back end tests a recursive
        // alias of the script, and accepts any value at a utility type's
        // reference (`declarations`).
        if synthesized {
            return match self.synthesized_reference(t, entry, walk) {
                Some(reference) => Ok(Some(reference)),
                // A defence: the reference names the alias just made.
                None => Err(Outside::Unexpressed(Cause::Unnamed).into()),
            };
        }
        let args = self.lower_label_arguments(
            entry,
            &alias.type_arguments,
            depth.saturating_add(1),
            walk,
        )?;
        Ok(Some(Type::alias_ref(
            Package(package.to_string()),
            entry.name.clone(),
            entry.mangled_name.clone(),
            args,
        )))
    }

    /// The arguments `arguments` of an application of the alias `entry`,
    /// as its label or back-edge writes them: each lowered at `depth`
    /// where the alias's body names its parameter, and elsewhere the
    /// parameter's bound, at the other arguments (`unknown` for a
    /// parameter of no known bound, and inside a bound for a parameter
    /// the body does not name). The checker interns a union by its
    /// members, so an application that differs from another only at such
    /// a parameter is the other's type, and keeps the other's arguments,
    /// which may name a type parameter of another place (`type A<T, X> =
    /// { k: A<X, number> } | null`) or have no lowering; there the
    /// argument changes nothing of the type, and is not lowered.
    pub(super) fn lower_label_arguments(
        &mut self,
        entry: &'l TypeSymbol,
        arguments: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Result<Vec<Type>, NotLowered> {
        let Some(named) = self
            .parameters_named(entry)
            .filter(|named| named.len() == arguments.len())
        else {
            return self.lower_types_within(arguments, depth, walk);
        };
        let mut lowered = Vec::with_capacity(arguments.len());
        for (argument, named) in arguments.iter().zip(named) {
            lowered.push(if named {
                Some(self.lower_type_within(*argument, depth, walk)?)
            } else {
                None
            });
        }
        Ok(at_unnamed_parameters(entry, lowered))
    }

    /// The alias that names `t`, with a type argument for each of its
    /// type parameters: the checker's, a missing one filled by its
    /// parameter's default as the pin fills an application's
    /// (`fillMissingTypeArguments`, which `getTypeAliasInstantiation`
    /// runs). The pin's alias of a reference through an import of the
    /// alias by name (`import { Foo } from "./m"`, a package's module) has
    /// the written arguments alone (`getTypeFromTypeAliasReference`'s
    /// `getTypeArgumentsFromNode`), where a reference in the alias's own
    /// module has them filled.
    pub(super) fn alias_of(&mut self, t: TypeId) -> Option<std::rc::Rc<TypeAlias>> {
        let alias = self.checker.ty(t).alias.clone()?;
        let parameters = self
            .checker
            .type_alias_links
            .try_get(alias.symbol)
            .filter(|links| alias.type_arguments.len() < links.type_parameters.len())
            .map(|links| links.type_parameters.clone());
        if let Some(parameters) = parameters {
            let min = self.checker.get_min_type_argument_count(&parameters);
            let type_arguments =
                self.checker
                    .fill_missing_type_arguments(&alias.type_arguments, &parameters, min);
            return Some(std::rc::Rc::new(TypeAlias {
                symbol: alias.symbol,
                type_arguments,
            }));
        }
        Some(alias)
    }

    /// The type `t` that the alias `alias` names.
    ///
    /// An alias of the global scope labels the type it stands for
    /// (`Type::Alias`), as upstream labels every alias but the bare
    /// utility types; a utility type the checker leaves unevaluated (over
    /// a type parameter) is the reference to the prelude's alias
    /// (`AliasRef`, upstream's deferred application). An alias the
    /// internal file writes (`Record`) labels nothing, as upstream
    /// resolves it itself.
    pub(super) fn lower_aliased_type(
        &mut self,
        t: TypeId,
        alias: &TypeAlias,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let (entry, package) = match self.type_declaration(alias.symbol) {
            TypeDeclaration::Declared(entry, package)
                if matches!(entry.kind, TypeKind::Alias { .. }) =>
            {
                (entry, package)
            }
            TypeDeclaration::Script => return Err(Outside::ScriptDeclaration.into()),
            // An alias of the internal file has no reference in the
            // contract: one whose declaration applies it again inside its
            // own body (`FlatArray`, at growing arguments), met inside
            // that body, has no form. Another (`Record`) met inside its
            // own application, through an argument, is written out again.
            TypeDeclaration::Unrendered => {
                if !self.alias_names_itself(alias.symbol) {
                    return self.lower_unaliased_type(t, depth, walk);
                }
                if walk.unrendered.contains(&alias.symbol) {
                    return Err(Outside::Unexpressed(Cause::Unnamed).into());
                }
                walk.unrendered.push(alias.symbol);
                let body = self.lower_unaliased_type(t, depth, walk);
                walk.unrendered.pop();
                return body;
            }
            TypeDeclaration::Declared(..) | TypeDeclaration::View(_) => {
                return self.lower_unaliased_type(t, depth, walk);
            }
        };
        let below = depth.saturating_add(1);
        let utility = Utility::of(entry, package);
        // An application to a class's `this` (`Omit<this, "v">`, the rest
        // of a pattern of `this`, I-372), which the tree writes as the
        // class's instance: the application at the instance, whose body
        // is known.
        if utility.is_some()
            && self.is_deferred(t)
            && let Some(resolved) = self.at_class_instances(t, &alias.type_arguments)
        {
            return self.lower_type_within(resolved, depth, walk);
        }
        if utility.is_some() && self.is_deferred(t) {
            self.charge_nodes(walk, 1)?;
            let args = self.lower_types_within(&alias.type_arguments, below, walk)?;
            return Ok(Type::alias_ref(
                Package::prelude(),
                entry.name.clone(),
                entry.mangled_name.clone(),
                args,
            ));
        }
        // An alias of a function's block that lifts its type parameters:
        // the type it names at its instantiation, with no label, since the
        // checker keeps no argument for the parameters it lifts; met again
        // inside itself, it is its synthesized alias.
        if self.is_lifted_alias(entry) {
            walk.enter_alias(alias.symbol);
            let body = self.lower_unaliased_type(t, depth, walk);
            walk.leave_alias();
            return self.complete_synthesized(t, body?);
        }
        if utility == Some(Utility::Bare) {
            // Its synthesized alias's body too, if it was met inside
            // itself.
            let body = self.lower_unaliased_type(t, depth, walk)?;
            return self.complete_synthesized(t, body);
        }
        // The label is a node of the type, above what it names.
        self.charge_nodes(walk, 1)?;
        walk.enter_alias(alias.symbol);
        let body = self.lower_unaliased_type(t, below, walk);
        // The label names the alias's type arguments, lowered inside the
        // alias as its body is: what an argument holds of this
        // application is the reference to it there too, whatever was
        // lowered before.
        let args = match &body {
            // A utility type's arguments are its synthesized alias's too.
            Ok(_) if utility.is_some() => {
                Some(self.lower_types_within(&alias.type_arguments, below, walk))
            }
            Ok(_) => Some(self.lower_label_arguments(entry, &alias.type_arguments, below, walk)),
            Err(_) => None,
        };
        walk.leave_alias();
        // A script's alias that may report the failure itself is left it
        // where the application is lowered (`leave_to_alias`).
        let body = body?;
        // The body of the alias synthesized for this application, if it
        // was met inside itself, in its body or in its label's arguments
        // (`synthesized_reference`), and the references to it there.
        let (body, args) = match args {
            Some(Ok(args)) if utility.is_some() => {
                let (body, args) = self.complete_synthesized_with(t, body, args)?;
                (body, Some(Ok(args)))
            }
            args if utility.is_some() => (self.complete_synthesized(t, body)?, args),
            args => (body, args),
        };
        // Upstream's rule for these utility types, kept as a defence: the
        // checker keeps their alias on an object or a union only (an
        // array, a tuple or a primitive they give has none).
        if utility == Some(Utility::Labelled)
            && !matches!(body.without_aliases(), Type::Object { .. } | Type::Union(_))
        {
            return Ok(body);
        }
        // Where an argument has no lowering the type stands without its
        // label, which no reader of the tree needs (`Type::peel`).
        let args = match args {
            Some(Ok(args)) => args,
            Some(Err(NotLowered::Outside(_))) | None => return Ok(body),
            Some(Err(limit @ NotLowered::Limit(_))) => return Err(limit),
        };
        // The alias is written out with its body here.
        walk.labels
            .push(super::types::Label::Declared(alias.symbol));
        Ok(Type::alias_ty(
            Package(package.to_string()),
            entry.name.clone(),
            entry.mangled_name.clone(),
            args,
            Box::new(body),
        ))
    }

    /// The prelude's utility that the deferred conditional type `t` is the
    /// body of, with the arguments it is applied to, where that body has no
    /// form of its own: `Parameters` and `ReturnType`, whose declarations
    /// name `any`. A script's alias of one (`type Args<F extends …> =
    /// Parameters<F>`) is the checker's alias of the type in its place.
    pub(super) fn utility_of_conditional(
        &mut self,
        t: TypeId,
    ) -> Option<(&'l TypeSymbol, Vec<TypeId>)> {
        let (node, mapper) = match &self.checker.ty(t).data {
            TypeData::Conditional(conditional) => {
                // A defence: the checker never holds a root borrowed across
                // a query.
                (conditional.root.try_borrow().ok()?.node, conditional.mapper)
            }
            _ => return None,
        };
        let declaration = node.parent(self.ast);
        if declaration.is_nil() || declaration.kind(self.ast) != SyntaxKind::TypeAliasDeclaration {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let TypeDeclaration::Declared(entry, package) = self.type_declaration(symbol) else {
            return None;
        };
        if Utility::of(entry, package).is_none()
            || !matches!(entry.name.as_str(), "Parameters" | "ReturnType")
        {
            return None;
        }
        let parameters = self
            .checker
            .type_alias_links
            .try_get(symbol)?
            .type_parameters
            .clone();
        let arguments = parameters
            .iter()
            .map(|parameter| {
                if mapper.is_some() {
                    self.checker.instantiate_type(*parameter, mapper)
                } else {
                    *parameter
                }
            })
            .collect();
        Some((entry, arguments))
    }

    /// `t`, an application of an alias to `arguments`, with each argument
    /// that is the `this` type of a class of the script (which lowers to
    /// the class's instance, `types`' `class_of_this_type`), or an
    /// intersection with one (`Omit<this & Other, "k">`, the rest of a
    /// narrowed `this`'s pattern, I-448), instantiated as that instance;
    /// `None` where no argument is or holds one, or the application is
    /// still deferred.
    fn at_class_instances(&mut self, t: TypeId, arguments: &[TypeId]) -> Option<TypeId> {
        let mut sources = Vec::new();
        let mut targets = Vec::new();
        for argument in arguments {
            let parts = match &self.checker.ty(*argument).data {
                TypeData::Intersection(intersection) => {
                    intersection.union_or_intersection.types.to_vec()
                }
                _ => vec![*argument],
            };
            for part in parts {
                if let Some(class) = self.class_of_this_type(part)
                    && !sources.contains(&part)
                {
                    sources.push(part);
                    targets.push(class);
                }
            }
        }
        if sources.is_empty() {
            return None;
        }
        let mapper = self.checker.new_type_mapper(&sources, &targets);
        let resolved = self.checker.instantiate_type(t, mapper);
        (!self.is_deferred(resolved)).then_some(resolved)
    }

    /// The type a value of `t` is read through where `t` is one of the
    /// prelude's labelled utility types (`Partial`, `Required`,
    /// `Readonly`, `Pick`, `Omit`) the checker left unevaluated over a type
    /// parameter (`Omit<T, "v">`, the rest of a pattern of a `T extends P`;
    /// `Partial<Readonly<T>>` through the utilities in its arguments, and
    /// through the intersections there, `Omit<Readonly<T> & { t: number },
    /// "t">`; I-429, I-480), or a union of such and of types that are not
    /// generic (`Omit<T, "v"> | Partial<U>`, I-462): a view the checker
    /// relates the type to (`isTypeAssignableTo`, TypeScript's criterion),
    /// of which a member is then read as through a bound (TypeScript types
    /// the read `T["w"]`, the property's type at the bound). Of a utility,
    /// the application with each type parameter of its arguments
    /// instantiated at its base constraint (`Omit<P, "v">`), or, where the
    /// checker does not relate that one, the application as TypeScript
    /// reads its members ([`Self::read_application_at`]: `Required<T>` of an
    /// optional property's bound read as `T`'s at the bound, whose `w` is
    /// `T["w"]`, possibly `undefined`; `Pick<T, K | "a">` by the keys
    /// TypeScript knows it has, `Pick<P, "a">`); of a union, the union of
    /// its members' views. `None` for any other type.
    pub(super) fn utility_view(&mut self, t: TypeId) -> Option<TypeId> {
        // (Once per type: every read of a member asks, and the checker's
        // relation over a utility's nested applications is costly.)
        if let Some(view) = self.utility_views.get(&t) {
            return *view;
        }
        let view = self.compute_utility_view(t);
        self.utility_views.insert(t, view);
        view
    }

    /// The view a member that every value has of `Object` (`toString`) is
    /// read through of a value of `t`, where it is not
    /// [`Self::utility_view`]: `string | number` of a `Partial<T>`, `T
    /// extends string | number`, whose `{}` has no `toString` of its own and
    /// reads `Object`'s, as a number does.
    fn object_member_view(&mut self, t: TypeId) -> Option<TypeId> {
        self.utility_view(t)?;
        self.object_member_views.get(&t).copied()
    }

    /// [`Self::utility_view`] of the value `name` is read of, of the
    /// checker's type `t`.
    pub(super) fn utility_view_for(&mut self, t: TypeId, name: Option<&str>) -> Option<TypeId> {
        if name.is_some_and(|name| self.is_object_member(name))
            && let Some(view) = self.object_member_view(t)
        {
            return Some(view);
        }
        self.utility_view(t)
    }

    /// [`Self::utility_view_for`] of the receiver `receiver` of a member
    /// access; [`Self::utility_view`] of any other expression.
    pub(super) fn receiver_view_of(&mut self, receiver: Node) -> Option<TypeId> {
        let mut receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let ty = self.expression_facts(receiver)?.ty;
        // (Asked where it matters only: most types have no such view.)
        let name = self.object_member_view(ty).and_then(|_| {
            let mut access = receiver.parent(self.ast);
            while access.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
                receiver = access;
                access = access.parent(self.ast);
            }
            let reads = matches!(
                access.kind(self.ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) && access.expression(self.ast) == receiver;
            reads
                .then(|| self.accessed_member(access))
                .flatten()
                .map(|(_, name)| name)
        });
        self.utility_view_for(ty, name.as_deref())
    }

    /// [`Self::utility_view`], not yet known.
    fn compute_utility_view(&mut self, t: TypeId) -> Option<TypeId> {
        let members = match &self.checker.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => return self.application_view(t),
        };
        // (The union's members' views cost as the union written out, whose
        // members may share their aliases: bounded as one.)
        let mut sizes = rustc_hash::FxHashMap::default();
        if self.expanded_size(t, 0, &mut sizes) > MAX_VIEW_EXPANSION {
            return None;
        }
        // A union of utilities: each member through its own view, one at
        // least; another generic member (a type parameter's value, `T |
        // Partial<U>`) through its base constraint, as TypeScript reads a
        // union's members by each member's apparent type; a member that is
        // not generic is its own. Each member is related to its own view
        // (a utility's by `application_view`, another generic member's to
        // its bound here), so the union is to the union of the views: one
        // question per member, not the union's relation, which tries each
        // member against every view.
        let mut viewed = Vec::with_capacity(members.len());
        let mut of_object = Vec::with_capacity(members.len());
        let mut any = false;
        for member in members {
            if let Some(view) = self.utility_view(member) {
                any = true;
                of_object.push(self.object_member_view(member).unwrap_or(view));
                if self.named_member_views.contains(&member) {
                    self.named_member_views.insert(t);
                }
                viewed.push(view);
            } else if self.is_deferred(member) {
                let bound = self.checker.get_base_constraint_of_type(member);
                if bound.is_nil() {
                    return None;
                }
                // (A bound that is itself such a utility, `{ a: Partial<U>
                // }[K]` or a `T extends Partial<U>`, by its view, which the
                // checker relates it to, INT-101.)
                let view = if self.is_deferred(bound) {
                    any = true;
                    self.utility_view(bound)?
                } else {
                    bound
                };
                // (A question after the check, with its own instantiation
                // count.)
                self.checker.begin_query();
                if !self.checker.is_type_assignable_to(member, bound) {
                    return None;
                }
                of_object.push(self.object_member_view(bound).unwrap_or(view));
                viewed.push(view);
            } else {
                of_object.push(member);
                viewed.push(member);
            }
        }
        if !any {
            return None;
        }
        if of_object != viewed {
            let view = self.checker.get_union_type(&of_object);
            self.object_member_views.insert(t, view);
        }
        Some(self.checker.get_union_type(&viewed))
    }

    /// [`Self::utility_view`] of the application `t` of a labelled utility.
    fn application_view(&mut self, t: TypeId) -> Option<TypeId> {
        // (A generic mapped type the script writes in place, of no alias,
        // `o: { [K in keyof T]: T[K] }`, is of the type parameters of its
        // constraint, I-497.)
        let alias = self.alias_of(t);
        let viewed = match &alias {
            Some(alias) => self.is_viewed_application(t, alias.symbol),
            None => self.is_script_mapped_type(t),
        };
        if !self.is_deferred(t) {
            return None;
        }
        // (Another generic mapped type of the global scope, `Record<keyof T
        // | "c", string>`, has the members TypeScript knows of its keys.)
        if !viewed {
            let mut sizes = rustc_hash::FxHashMap::default();
            let mapped = self.checker.is_generic_mapped_type(t)
                && self.expanded_size(t, 0, &mut sizes) <= MAX_VIEW_EXPANSION;
            if !mapped {
                return None;
            }
            let view = self.known_members_view(t);
            return self.named_members_view(t, view);
        }
        // The type parameters of the arguments, through the arguments of the
        // aliases among them (`Partial<Readonly<T>>`, `Exclude<T, string>`, a
        // script's mapped alias), the parts of the intersections and the
        // members of the unions there (`Omit<Readonly<T> & { t: number },
        // "t">`, `Pick<T | U, K | "a">`) and the type a `keyof` reads
        // (`keyof (T | U)`): the application is the generic value the
        // validator takes (`is_generic_value`), whatever its arguments, and
        // the checker's relation decides the view. A type parameter met only
        // in a key of `Pick` or `Omit` (`K` of `Pick<T, K | "a">`) is no
        // view's to instantiate at its bound: TypeScript reads the members
        // by the keys of the lower bound (`read_application`), where a
        // bound of `keyof T` or `string` would make a view of every key.
        // Each type looked at once in each place; an explicit stack, as deep
        // as the checker built the type.
        let mut parameters: Vec<TypeId> = Vec::new();
        let mut keys_only = false;
        let mut pending: Vec<(TypeId, bool)> = Vec::new();
        match &alias {
            Some(alias) => self.push_arguments(alias, false, &mut pending),
            None => {
                let constraint = self.checker.get_constraint_type_from_mapped_type(t);
                pending.push((constraint, false));
            }
        }
        let mut seen: rustc_hash::FxHashSet<(TypeId, bool)> = rustc_hash::FxHashSet::default();
        while let Some((argument, key)) = pending.pop() {
            if !seen.insert((argument, key)) {
                continue;
            }
            // An application to a class's `this` is lowered at the class's
            // instance already (`at_class_instances`, I-372): no view.
            if self.class_of_this_type(argument).is_some() {
                return None;
            }
            if self
                .checker
                .ty(argument)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            {
                if key {
                    keys_only = true;
                } else if !parameters.contains(&argument) {
                    parameters.push(argument);
                }
                continue;
            }
            if let Some(inner) = self.alias_of(argument) {
                self.push_arguments(&inner, key, &mut pending);
                continue;
            }
            match &self.checker.ty(argument).data {
                TypeData::Intersection(intersection) => pending.extend(
                    intersection
                        .union_or_intersection
                        .types
                        .iter()
                        .map(|part| (*part, key)),
                ),
                TypeData::Union(union) => pending.extend(
                    union
                        .union_or_intersection
                        .types
                        .iter()
                        .map(|member| (*member, key)),
                ),
                // (`keyof X` reads `X`'s keys: `X` is no key.)
                TypeData::Index(index) => pending.push((index.target, false)),
                _ => {}
            }
        }
        if parameters.is_empty() && !keys_only {
            return None;
        }
        // The checker's questions of a view cost as the application written
        // out as a tree (its relation and its instantiations visit each
        // place of a shared alias again): past a bound, no view.
        let mut sizes = rustc_hash::FxHashMap::default();
        if self.expanded_size(t, 0, &mut sizes) > MAX_VIEW_EXPANSION {
            return None;
        }
        let mut targets = Vec::with_capacity(parameters.len());
        for parameter in &parameters {
            targets.push(self.bound_or_unknown(*parameter));
        }
        // (A question after the check, with its own instantiation count.)
        self.checker.begin_query();
        let mapper = self.checker.new_type_mapper(&parameters, &targets);
        let resolved = self.checker.instantiate_type(t, mapper);
        // (A utility that makes members optional over a primitive's bound
        // has empty objects among its values, which the instance at the
        // bounds holds none of, though the checker relates the utility to it
        // by its alias: `Partial<T>` to `Partial<string | number>`, which is
        // `string | number`.)
        let keeps_values = self.keeps_member_values(t, &parameters);
        let primitive = self.is_primitive_union(resolved);
        let related = self.related_view(t, resolved);
        if !keeps_values
            && (primitive || self.makes_members_optional(t, &parameters, &targets))
            && let Some(view) = self.primitive_or_object_view(t, resolved, &parameters, &targets)
            && (related.is_none() || self.is_written_small(view))
        {
            if let Some(related) = related {
                self.object_member_views.insert(t, related);
            }
            return if primitive {
                self.named_members_view(t, Some(view))
            } else {
                Some(view)
            };
        }
        if let Some(resolved) = related {
            // (The instance at a bound of every key, `keyof T` of a `T` that
            // names none, reads its members by a symbol too, which the
            // tree's object types hold no signature for: the members a name
            // reads, by TypeScript's own keys of `t`.)
            if self.is_indexed_by_symbol(resolved)
                && let Some(known) = self.known_members_view(t)
            {
                return self.named_members_view(t, Some(known));
            }
            return related;
        }
        // Of one type parameter whose bound is primitive, the application at
        // the bound that is the bound itself (`Partial<T>` of a `T extends
        // string` is `string`, I-500): TypeScript's instantiation of a
        // homomorphic mapped type gives each primitive as it is
        // (`instantiateMappedType`), and where each mapped type of the
        // application maps each property to its own type and makes none
        // optional (`T[K]`: the prelude's `Required`, `Readonly`), a value of
        // it is one of the type parameter (the checker relates a source to
        // it only where the source is related to the type parameter): every
        // value is the type parameter's own, read through its bound, as
        // TypeScript reads its members by the bound's (`T["length"]`). (A
        // mapped type of another template, `{ [K in keyof T]: () => string
        // }`, holds objects too, which the checker relates by keys and
        // template; and one that makes its members optional, `Partial<T>`,
        // an empty object, which the checker relates to any such mapped
        // type: I-518.)
        if let ([parameter], [bound]) = (parameters.as_slice(), targets.as_slice())
            && self.is_primitive_union(resolved)
            && self.maps_values_as_they_are(t, &[*parameter])
        {
            // (Identical, as `boolean` is to `Readonly<boolean>`'s `true |
            // false`.)
            self.checker.begin_query();
            if self.checker.is_type_identical_to(resolved, *bound) {
                return Some(resolved);
            }
        }
        // Where the checker does not relate the application at the bounds,
        // the application as TypeScript reads its members, related to it,
        // and that at the bounds, related in turn (`Required<T>` to `T`,
        // `T` to its bound, a union `A | B` among them).
        self.checker.begin_query();
        let mut memo = rustc_hash::FxHashMap::default();
        let read = self.read_application_at(t, 0, &mut memo);
        if let Some(read) = read.filter(|read| *read != t) {
            self.checker.begin_query();
            if self.checker.is_type_assignable_to(t, read) {
                self.checker.begin_query();
                let view = self.checker.instantiate_type(read, mapper);
                if let Some(view) = self.related_view(read, view) {
                    return Some(view);
                }
            }
        }
        if let Some(view) = self.members_view(t, resolved) {
            return Some(view);
        }
        // (Every value of a utility that keeps the values of the members is
        // one of the instance at the bounds, which the checker does not
        // relate it to: of an `as` clause, or of several type parameters.
        // An array's of an `as` clause is an object of the array's members,
        // which no array is.)
        let holds_primitive = self.holds_primitive(resolved);
        let view = if holds_primitive && keeps_values && !self.holds_array(&targets) {
            Some(resolved)
        } else {
            let view = if holds_primitive && !keeps_values {
                self.primitive_or_object_view(t, resolved, &parameters, &targets)
            } else {
                None
            };
            // (By its known members, a value that is an object: the
            // primitives of the instance are beside them.)
            view.or_else(|| {
                let known = self.known_members_view(t)?;
                let mut members = self.union_members(resolved);
                members.retain(|member| {
                    self.checker
                        .ty(*member)
                        .flags
                        .intersects(TypeFlags::PRIMITIVE)
                });
                members.push(known);
                Some(self.checker.get_union_type(&members))
            })
        };
        self.named_members_view(t, view)
    }

    /// The base constraint of the type parameter `parameter`, and `unknown`
    /// where the checker finds none: a plain `T`, or one bounded by another of
    /// none (`U extends T`, `U extends T[K]`), is read as one that writes
    /// `extends unknown` (`Readonly<T & Foo>` as `Readonly<unknown & Foo>`,
    /// I-2937). (A circular bound has none either, which is the checker's
    /// error.)
    fn bound_or_unknown(&mut self, parameter: TypeId) -> TypeId {
        let bound = self.checker.get_base_constraint_of_type(parameter);
        if bound.is_nil()
            || self
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        {
            self.checker.unknown_type
        } else {
            bound
        }
    }

    /// Whether the tree writes `view` in at most [`MAX_WRITTEN_VIEW`] parts.
    fn is_written_small(&mut self, view: TypeId) -> bool {
        self.lower_type(view).is_ok_and(|written| {
            written.is_some_and(|written| {
                measure(&written, MAX_WRITTEN_VIEW, MAX_TYPE_DEPTH)
                    .is_ok_and(|extent| extent.nodes <= MAX_WRITTEN_VIEW)
            })
        })
    }

    /// `view`, noted as one that the members a name reads of a value of `t`
    /// are read through, and no element by a generic key
    /// ([`Self::is_viewed_by_name_only`]).
    fn named_members_view(&mut self, t: TypeId, view: Option<TypeId>) -> Option<TypeId> {
        if view.is_some() {
            self.named_member_views.insert(t);
        }
        view
    }

    /// Whether an element by a generic key of a value of `ty` is read of the
    /// value as it is (`o[k]` of a `Partial<T>`, `T extends string`, `k:
    /// keyof T`), whatever its [`Self::utility_view`]: JavaScript reads a
    /// primitive's member and an object's by the key's name alike.
    pub(super) fn is_viewed_by_name_only(&mut self, ty: TypeId) -> bool {
        let parts = match &self.checker.ty(ty).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => vec![ty],
        };
        // (Its view is found first, which notes it.)
        parts.into_iter().any(|part| {
            self.utility_view(part).is_some() && self.named_member_views.contains(&part)
        })
    }

    /// Whether one of `bounds`, or a member of one, is an array or a tuple.
    fn holds_array(&mut self, bounds: &[TypeId]) -> bool {
        bounds.iter().any(|bound| {
            self.union_members(*bound)
                .into_iter()
                .any(|member| self.checker.is_array_or_tuple_type(member))
        })
    }

    /// Whether `t` is a primitive or a union with one.
    fn holds_primitive(&mut self, t: TypeId) -> bool {
        self.union_members(t).into_iter().any(|member| {
            self.checker
                .ty(member)
                .flags
                .intersects(TypeFlags::PRIMITIVE)
        })
    }

    /// The view of the generic application `t` over type parameters
    /// `parameters` of the bounds `bounds`, where TypeScript's instance at
    /// the bounds, `resolved`, holds a primitive (`Partial<string>` is
    /// `string`) and `t` does not hold the values of the type parameters as
    /// they are ([`Self::maps_values_as_they_are`]): that instance beside the
    /// application at the object type each primitive's members are read of
    /// (`getApparentType`: `string | Partial<String>`), where the checker
    /// relates `t` to it. A value of `t` is a value of the primitive, or an
    /// object the checker relates to `t` by its keys and its template (a
    /// `Record<keyof T, () => string>` to `{ [K in keyof T]: () => string
    /// }`) or, where `t` makes its members optional, an empty object
    /// (`isEmptyObjectType`): `dispatch` tells them apart by the value
    /// (I-518).
    fn primitive_or_object_view(
        &mut self,
        t: TypeId,
        resolved: TypeId,
        parameters: &[TypeId],
        bounds: &[TypeId],
    ) -> Option<TypeId> {
        if !self.holds_primitive(resolved) || self.maps_values_as_they_are(t, parameters) {
            return None;
        }
        let objects = self.apparent_bounds(bounds);
        self.checker.begin_query();
        let mapper = self.checker.new_type_mapper(parameters, &objects);
        let object = self.checker.instantiate_type(t, mapper);
        let view = self.checker.get_union_type(&[resolved, object]);
        // (Related to a part, by its alias, it is to the whole: of a union
        // `Partial<String | Number>` the whole keeps no alias.)
        self.related_view(t, view)
            .or_else(|| self.related_view(t, object).map(|_| view))
    }

    /// The bounds `bounds`, with the object type a primitive's members are
    /// read of (`getApparentType`) for each primitive.
    fn apparent_bounds(&mut self, bounds: &[TypeId]) -> Vec<TypeId> {
        let mut objects = Vec::with_capacity(bounds.len());
        for bound in bounds {
            let members = self.union_members(*bound);
            let mut apparent = Vec::with_capacity(members.len());
            for member in members {
                apparent.push(self.checker.get_apparent_type_exported(member));
            }
            objects.push(self.checker.get_union_type(&apparent));
        }
        objects
    }

    /// Whether the generic application `t` over the type parameters
    /// `parameters` of the bounds `bounds` makes a member of a primitive's
    /// object type optional, none of which is: an empty object is a value
    /// of such a utility.
    fn makes_members_optional(
        &mut self,
        t: TypeId,
        parameters: &[TypeId],
        bounds: &[TypeId],
    ) -> bool {
        let mut primitives = Vec::with_capacity(bounds.len());
        for bound in bounds {
            let mut members = self.union_members(*bound);
            members.retain(|member| {
                self.checker
                    .ty(*member)
                    .flags
                    .intersects(TypeFlags::PRIMITIVE)
            });
            primitives.push(if members.is_empty() {
                *bound
            } else {
                self.checker.get_union_type(&members)
            });
        }
        let objects = self.apparent_bounds(&primitives);
        self.checker.begin_query();
        let mapper = self.checker.new_type_mapper(parameters, &objects);
        let instance = self.checker.instantiate_type(t, mapper);
        self.union_members(instance).into_iter().any(|part| {
            let properties = self.checker.get_properties_of_type(part).to_vec();
            properties.into_iter().any(|property| {
                self.checker
                    .sym(property)
                    .flags
                    .intersects(crate::prelude::SymbolFlags::OPTIONAL)
            })
        })
    }

    /// The view of the generic mapped type `t` by the members TypeScript
    /// knows it has (`getPropertiesOfType`, `getIndexInfosOfType`: those of
    /// the keys' lower bound), where the application at the bounds is none:
    /// the prelude's `Pick` of `t` by their names, each of its own type
    /// (`Pick<Record<Exclude<keyof T, "b"> | "c", string>, "a" | "c">`,
    /// I-518), where the checker relates `t` to it. (No key of `Pick` names a
    /// unique symbol's member.) `None` where it knows none, or more than
    /// [`MAX_KNOWN_MEMBERS`].
    fn known_members_view(&mut self, t: TypeId) -> Option<TypeId> {
        let pick = self.checker.get_global_type_alias_symbol("Pick", 2, false);
        if pick.is_nil() {
            return None;
        }
        self.checker.begin_query();
        let properties = self.checker.get_properties_of_type(t).to_vec();
        if properties.len() > MAX_KNOWN_MEMBERS {
            return None;
        }
        let mut keys = Vec::with_capacity(properties.len());
        for property in properties {
            let name = self.checker.sym(property).name;
            if name.is_internal() {
                continue;
            }
            let name = literal_text(self.ast.names.text(&name));
            keys.push(
                self.checker
                    .get_string_literal_type(&crate::sources::port_text(&name)),
            );
        }
        for info in self.checker.get_index_infos_of_type(t).to_vec() {
            let key = self.checker.index_info(info).key_type;
            // (No member is read by a symbol through this view.)
            if !self.is_symbol_key(key) {
                keys.push(key);
            }
        }
        if keys.is_empty() {
            return None;
        }
        let keys = self.checker.get_union_type(&keys);
        let view = self
            .checker
            .get_type_alias_instantiation(pick, &[t, keys], None);
        self.related_view(t, view)
    }

    /// Whether the key type `key` of an index signature is of symbols.
    fn is_symbol_key(&self, key: TypeId) -> bool {
        self.checker
            .ty(key)
            .flags
            .intersects(TypeFlags::ES_SYMBOL_LIKE)
    }

    /// Whether a value of `ty` is read by any symbol: an index signature's.
    fn is_indexed_by_symbol(&mut self, ty: TypeId) -> bool {
        let infos = self.checker.get_index_infos_of_type(ty).to_vec();
        infos
            .into_iter()
            .any(|info| self.is_symbol_key(self.checker.index_info(info).key_type))
    }

    /// The view of the generic application `t`, where the checker relates
    /// it to its application at the bounds, `resolved`, as a whole by no
    /// view, as the members of `resolved` that `t`'s own members of their
    /// names are related to (the prelude's `Pick` of `resolved` by those
    /// names) and `t`'s own other members (its `Pick` by theirs), where the
    /// checker relates `t` to that view: `Partial<T & { a: (x: T) => void
    /// }>`, whose `a` of a function of `T` fits no function of the bound, is
    /// `Pick<Partial<P & { a: (x: P) => void }>, "w"> & Pick<Partial<T & {
    /// a: (x: T) => void }>, "a">`, read by its `w` at the bound and its `a`
    /// as TypeScript reads each member, by its own type
    /// (`getPropertyOfType`, I-504). `None` where `resolved` is no
    /// evaluated object type, has no member `t` has, or has one of a name
    /// the checker keeps internal (a unique symbol's).
    fn members_view(&mut self, t: TypeId, resolved: TypeId) -> Option<TypeId> {
        if self.is_deferred(resolved)
            || !self
                .checker
                .ty(resolved)
                .flags
                .intersects(TypeFlags::OBJECT)
        {
            return None;
        }
        let pick = self.checker.get_global_type_alias_symbol("Pick", 2, false);
        if pick.is_nil() {
            return None;
        }
        let mut kept = Vec::new();
        let mut own_keys = Vec::new();
        for property in self.checker.get_properties_of_type(resolved).to_vec() {
            // (A name the checker keeps internal, a unique symbol's, no key
            // of `Pick` names: no view.)
            let name = self.checker.sym(property).name;
            if name.is_internal() {
                return None;
            }
            let name = literal_text(self.ast.names.text(&name));
            let own = self
                .checker
                .get_property_of_type_exported(t, &crate::sources::port_text(&name));
            if own.is_nil() {
                continue;
            }
            let source = self.checker.get_type_of_symbol(own);
            let target = self.checker.get_type_of_symbol(property);
            let key = self
                .checker
                .get_string_literal_type(&crate::sources::port_text(&name));
            // (A question after the check, with its own instantiation
            // count.)
            self.checker.begin_query();
            if self.checker.is_type_assignable_to(source, target) {
                kept.push(key);
            } else {
                own_keys.push(key);
            }
        }
        let mut parts = Vec::with_capacity(2);
        for (of, keys) in [(resolved, kept), (t, own_keys)] {
            if !keys.is_empty() {
                let keys = self.checker.get_union_type(&keys);
                parts.push(
                    self.checker
                        .get_type_alias_instantiation(pick, &[of, keys], None),
                );
            }
        }
        let view = match parts.as_slice() {
            [] => return None,
            [part] => *part,
            _ => self.checker.get_intersection_type(&parts),
        };
        self.related_view(t, view)
    }

    /// Whether `t` is one of the type parameters `parameters` or a union of
    /// them, or a chain of mapped types over it each of which maps each
    /// property to its own type and makes none optional: the prelude's
    /// `Required` and `Readonly`, and a homomorphic mapped type of the script
    /// whose template is `T[K]`, that has no `as` clause and no `?`
    /// modifier; at most the pin's instantiation depth of them.
    fn maps_values_as_they_are(&mut self, t: TypeId, parameters: &[TypeId]) -> bool {
        self.maps_to_own_values(t, parameters, Keeping::Every)
    }

    /// [`Self::maps_values_as_they_are`], of the prelude's `Pick` and `Omit`
    /// and of the mapped types of an `as` clause too: every value of `t` is
    /// one of the application at the bounds, for the checker relates no
    /// other source to a member's own type (`T[K]`).
    fn keeps_member_values(&mut self, t: TypeId, parameters: &[TypeId]) -> bool {
        self.maps_to_own_values(t, parameters, Keeping::Some)
    }

    fn maps_to_own_values(&mut self, t: TypeId, parameters: &[TypeId], keeping: Keeping) -> bool {
        let mut current = t;
        for _ in 0..MAX_READ_DEPTH {
            if self
                .union_members(current)
                .iter()
                .all(|member| parameters.contains(member))
            {
                return true;
            }
            if let Some(mapped) = self.mapped_as_it_is(current) {
                current = mapped;
                continue;
            }
            let alias = self.alias_of(current);
            if keeping == Keeping::Some
                && let Some(alias) = &alias
                && matches!(
                    self.labelled_utility(alias.symbol),
                    Some(Labelled::Pick | Labelled::Omit)
                )
                && let [argument, _] = alias.type_arguments.as_slice()
            {
                current = *argument;
                continue;
            }
            match self.own_values_source(current) {
                Some(source) if keeping == Keeping::Some && !self.makes_optional(current) => {
                    current = source;
                }
                Some(_) | None => return false,
            }
        }
        false
    }

    /// The type whose values the generic mapped type `t` types as they are:
    /// `X` of the prelude's `Required<X>` and `Readonly<X>`, and of a
    /// homomorphic mapped type of the script over it whose template is
    /// `X[K]`, that has no `as` clause and no `?` modifier. `None` for any
    /// other type.
    fn mapped_as_it_is(&mut self, t: TypeId) -> Option<TypeId> {
        if let Some(alias) = self.alias_of(t)
            && matches!(
                self.labelled_utility(alias.symbol),
                Some(Labelled::Required | Labelled::Readonly)
            )
            && let [argument] = alias.type_arguments.as_slice()
        {
            return Some(*argument);
        }
        if self.makes_optional(t) {
            return None;
        }
        self.homomorphic_identity_source(t)
    }

    /// [`Self::mapped_as_it_is`] of `t` until a type that is no such mapped
    /// type (`t` itself, where it is none).
    pub(super) fn innermost_mapped_as_it_is(&mut self, t: TypeId) -> TypeId {
        let mut current = t;
        for _ in 0..MAX_READ_DEPTH {
            let Some(mapped) = self.mapped_as_it_is(current) else {
                break;
            };
            current = mapped;
        }
        current
    }

    /// The type argument of `t`, an instance of an alias whose own body maps
    /// that type parameter as it is ([`Self::mapped_as_it_is`]); `None` for
    /// any other type.
    pub(super) fn argument_mapped_as_it_is(&mut self, t: TypeId) -> Option<TypeId> {
        let alias = self.alias_of(t)?;
        let declared = self.checker.get_declared_type_of_symbol(alias.symbol);
        let parameter = self.mapped_as_it_is(declared)?;
        let position = self
            .checker
            .get_local_type_parameters_of_class_or_interface_or_type_alias(alias.symbol)
            .iter()
            .position(|own| *own == parameter)?;
        alias.type_arguments.get(position).copied()
    }

    /// Whether `t` is a generic mapped type of the script of a `?` modifier.
    fn makes_optional(&mut self, t: TypeId) -> bool {
        self.is_script_mapped_type(t)
            && self
                .checker
                .get_mapped_type_modifiers(t)
                .intersects(crate::prelude::MappedTypeModifiers::INCLUDE_OPTIONAL)
    }

    /// The type `T` a generic mapped type of the script maps each property
    /// of to its own type (`{ [K in keyof T]: T[K] }`, any modifiers, no
    /// `as` clause); `None` for any other type.
    fn homomorphic_identity_source(&mut self, t: TypeId) -> Option<TypeId> {
        if self.is_script_mapped_type(t) && self.checker.get_name_type_from_mapped_type(t).is_some()
        {
            return None;
        }
        self.own_values_source(t)
    }

    /// [`Self::homomorphic_identity_source`], of a mapped type of an `as`
    /// clause too.
    fn own_values_source(&mut self, t: TypeId) -> Option<TypeId> {
        if !self.is_script_mapped_type(t) {
            return None;
        }
        let variable = self.checker.get_homomorphic_type_variable(t);
        if variable.is_nil() {
            return None;
        }
        let modifiers = self.checker.get_modifiers_type_from_mapped_type(t);
        let key = self.checker.get_type_parameter_from_mapped_type(t);
        let template = self.checker.get_template_type_from_mapped_type(t);
        match &self.checker.ty(template).data {
            TypeData::IndexedAccess(access)
                if access.object_type == modifiers && access.index_type == key =>
            {
                Some(modifiers)
            }
            _ => None,
        }
    }

    /// Whether every member of the checker's type `t` is a primitive type.
    fn is_primitive_union(&mut self, t: TypeId) -> bool {
        let members = match &self.checker.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![t],
        };
        members.iter().all(|member| {
            self.checker
                .ty(*member)
                .flags
                .intersects(TypeFlags::PRIMITIVE)
        })
    }

    /// `view`, where it is an evaluated view of the generic `t` that the
    /// checker relates `t` to.
    fn related_view(&mut self, t: TypeId, view: TypeId) -> Option<TypeId> {
        if self.is_deferred(view) {
            return None;
        }
        self.checker.begin_query();
        self.checker.is_type_assignable_to(t, view).then_some(view)
    }

    /// The application `t` of the utilities in it as TypeScript reads its
    /// members (`resolveMappedTypeMembers`): `Required<X>` as `X`, since
    /// the removal of `undefined` from an optional property does not reach
    /// a generic property's type (`Required<T>`'s `w` is `T["w"]`, of the
    /// bound's `number | undefined`); the keys of `Pick<X, K>` at their
    /// lower bound (`getLowerBoundOfKeyType`: `K | "a"` has `"a"`), less
    /// the generic ones, which make no member (`addMemberForKeyType`);
    /// another utility, or an intersection, of its arguments or parts read
    /// so. `None` past the pin's instantiation depth (100), as the checker
    /// instantiates no deeper.
    ///
    /// Each type is read once (`memo`): the checker shares a type among its
    /// places, so an alias applied twice in each of its arguments' aliases
    /// is a graph, not a tree.
    fn read_application_at(
        &mut self,
        t: TypeId,
        depth: u32,
        memo: &mut rustc_hash::FxHashMap<TypeId, Option<TypeId>>,
    ) -> Option<TypeId> {
        if let Some(read) = memo.get(&t) {
            return *read;
        }
        let read = self.read_application_once(t, depth, memo);
        memo.insert(t, read);
        read
    }

    fn read_application_once(
        &mut self,
        t: TypeId,
        depth: u32,
        memo: &mut rustc_hash::FxHashMap<TypeId, Option<TypeId>>,
    ) -> Option<TypeId> {
        // (A defence of the recursion: `expanded_size` stops first along the
        // same walk.)
        if depth >= MAX_READ_DEPTH {
            return None;
        }
        let depth = depth.saturating_add(1);
        if let Some(modifiers) = self.required_mapped_type(t) {
            return self.read_application_at(modifiers, depth, memo);
        }
        if let Some(alias) = self.alias_of(t)
            && self.is_viewed_alias(alias.symbol)
        {
            let labelled = self.labelled_utility(alias.symbol);
            let arguments = alias.type_arguments.to_vec();
            if labelled == Some(Labelled::Required)
                && let [argument] = arguments.as_slice()
            {
                return self.read_application_at(*argument, depth, memo);
            }
            let mut read = Vec::with_capacity(arguments.len());
            for (index, argument) in arguments.iter().enumerate() {
                read.push(if labelled == Some(Labelled::Pick) && index == 1 {
                    // (A generic key of the lower bound, a type parameter,
                    // makes no member: `addMemberForKeyType`.)
                    let lower = self.checker.get_lower_bound_of_key_type(*argument);
                    self.checker.filter_type(lower, &mut |checker, key| {
                        !checker.could_contain_type_variables(key)
                    })
                } else {
                    self.read_application_at(*argument, depth, memo)?
                });
            }
            if read == arguments {
                return Some(t);
            }
            return Some(
                self.checker
                    .get_type_alias_instantiation(alias.symbol, &read, None),
            );
        }
        if let TypeData::Intersection(intersection) = &self.checker.ty(t).data {
            let parts = intersection.union_or_intersection.types.to_vec();
            let mut read = Vec::with_capacity(parts.len());
            for part in &parts {
                read.push(self.read_application_at(*part, depth, memo)?);
            }
            if read == parts {
                return Some(t);
            }
            return Some(self.checker.get_intersection_type(&read));
        }
        Some(t)
    }

    /// Whether `t`, an application of the alias `symbol`, is one a view
    /// reads: a labelled utility's, or a generic mapped type an alias of
    /// the script names (`type M<T> = { [K in keyof T]: T[K] }`, I-497),
    /// whose members TypeScript reads as a labelled utility's, by the keys
    /// of its constraint (`resolveMappedTypeMembers`).
    fn is_viewed_application(&mut self, t: TypeId, symbol: SymbolId) -> bool {
        if self.labelled_utility(symbol).is_some() {
            return true;
        }
        self.is_declared_by_script(symbol) && self.is_script_mapped_type(t)
    }

    /// Whether `t` is a generic mapped type the script declares (its own
    /// symbol's declaration, an alias's body or a type written in place).
    fn is_script_mapped_type(&mut self, t: TypeId) -> bool {
        let (object_flags, symbol) = {
            let ty = self.checker.ty(t);
            (ty.object_flags, ty.symbol)
        };
        object_flags.intersects(ObjectFlags::MAPPED)
            && self.is_declared_by_script(symbol)
            && self.checker.is_generic_mapped_type(t)
    }

    /// The type `t` of a generic mapped type of the script that maps each
    /// property of a type to its own type and makes it required
    /// (`type Q<T> = { [K in keyof T]-?: T[K] }`, as the prelude's
    /// `Required` is) where the members are read as TypeScript reads them:
    /// that type, whose members' types the removal of `undefined` does
    /// not reach where they are generic (`T["w"]`, I-497). `None` for any
    /// other type.
    fn required_mapped_type(&mut self, t: TypeId) -> Option<TypeId> {
        if !self.is_script_mapped_type(t)
            || !self
                .checker
                .get_mapped_type_modifiers(t)
                .intersects(crate::prelude::MappedTypeModifiers::EXCLUDE_OPTIONAL)
        {
            return None;
        }
        self.homomorphic_identity_source(t)
    }

    /// Pushes the type arguments of the application `alias` for
    /// [`Self::application_view`]'s walk, each marked where it is a key:
    /// the second argument of `Pick` and `Omit`, and every argument of an
    /// alias met in a key (`key`).
    fn push_arguments(&mut self, alias: &TypeAlias, key: bool, pending: &mut Vec<(TypeId, bool)>) {
        let keyed = matches!(
            self.labelled_utility(alias.symbol),
            Some(Labelled::Pick | Labelled::Omit)
        );
        pending.extend(
            alias
                .type_arguments
                .iter()
                .enumerate()
                .map(|(index, argument)| (*argument, key || (keyed && index == 1))),
        );
    }

    /// The labelled utility of the prelude `symbol` names; `None` for any
    /// other symbol.
    fn labelled_utility(&mut self, symbol: SymbolId) -> Option<Labelled> {
        let TypeDeclaration::Declared(entry, package) = self.type_declaration(symbol) else {
            return None;
        };
        if Utility::of(entry, package) != Some(Utility::Labelled) {
            return None;
        }
        Labelled::of(&entry.name)
    }

    /// The places of `t` written out as a tree, as the checker's relation
    /// and instantiation visit them: every kind of type by its parts (an
    /// intersection's and a union's members, the type a `keyof` reads, an
    /// indexed access's object and key, a conditional type's check,
    /// extends, true and false types, a template literal's and a string
    /// mapping's types, a substitution's base and constraint, a type
    /// parameter's constraint, at which the views instantiate it), a
    /// mapped type by its constraint and template (a labelled utility's by
    /// its arguments), an object type by the members the relation reads
    /// ([`member_types`]: an anonymous one's, an interface's or a class's
    /// of the script, with a reference's type arguments; the global
    /// scope's by its arguments alone, their bodies fixed), any other by
    /// its alias's arguments; each type's count found once (`sizes`, a type
    /// met again inside itself counted once). Past [`MAX_VIEW_EXPANSION`]
    /// (or the pin's instantiation depth, 100), more than it.
    fn expanded_size(
        &mut self,
        t: TypeId,
        depth: u32,
        sizes: &mut rustc_hash::FxHashMap<TypeId, u64>,
    ) -> u64 {
        if let Some(size) = sizes.get(&t) {
            return *size;
        }
        let over = MAX_VIEW_EXPANSION.saturating_add(1);
        if depth >= MAX_READ_DEPTH {
            return over;
        }
        // (A type inside itself: its place counted once.)
        sizes.insert(t, 1);
        let children = self.expansion_children(t);
        let mut size: u64 = 1;
        for child in children {
            size = size.saturating_add(self.expanded_size(child, depth.saturating_add(1), sizes));
            if size > MAX_VIEW_EXPANSION {
                size = over;
                break;
            }
        }
        sizes.insert(t, size);
        size
    }

    /// Whether the type symbol `symbol` is declared in the script, not in a
    /// file of the global scope.
    fn is_declared_by_script(&mut self, symbol: SymbolId) -> bool {
        if symbol.is_nil() {
            return false;
        }
        let Some(declaration) = self.checker.sym(symbol).declarations.first().copied() else {
            return false;
        };
        self.library_file(declaration).is_none()
    }

    /// The types the lowering of `t` writes in it, as
    /// [`Self::lower_type_kind`] writes each kind of type: under an alias's
    /// label its arguments, but one its body does not name
    /// ([`Self::lower_label_arguments`]), and the parts of its body
    /// ([`Self::written_parts`]). (`Omit<this, "a">` is written as its
    /// instance's members, which only its lowering finds.)
    pub(super) fn written_children(&mut self, t: TypeId) -> Vec<TypeId> {
        let mut children = Vec::new();
        if let Some(alias) = self.alias_of(t)
            && let TypeDeclaration::Declared(entry, package) = self.type_declaration(alias.symbol)
            && matches!(entry.kind, TypeKind::Alias { .. })
        {
            let utility = Utility::of(entry, package);
            if utility.is_some() && self.is_deferred(t) {
                return alias.type_arguments.to_vec();
            }
            let named = if utility.is_none() {
                self.parameters_named(entry)
            } else {
                None
            };
            let is_named = |index: usize| {
                named
                    .as_ref()
                    .and_then(|named| named.get(index))
                    .is_none_or(|named| *named)
            };
            let arguments = alias.type_arguments.iter().enumerate();
            children.extend(
                arguments
                    .filter(|(index, _)| is_named(*index))
                    .map(|(_, argument)| *argument),
            );
        }
        children.extend(self.written_parts(t));
        children
    }

    /// The types the lowering of `t` without its alias writes in it
    /// ([`Self::lower_unaliased_type`]): a type parameter by its name, an
    /// interface's or a class's reference by its type arguments, an object
    /// type by its members, as an intersection of object types is with no
    /// generic mapped type among them. One with a generic mapped type is
    /// written by its own members or by those, as
    /// [`Self::is_mapped_intersection`] says; here by its own, of which it
    /// asks.
    fn written_parts(&mut self, t: TypeId) -> Vec<TypeId> {
        let (flags, object_flags) = {
            let ty = self.checker.ty(t);
            (ty.flags, ty.object_flags)
        };
        if flags.intersects(TypeFlags::ENUM_LIKE | TypeFlags::TYPE_PARAMETER) {
            return Vec::new();
        }
        if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
            let reduced = self.checker.get_reduced_type(t);
            if reduced != t {
                return vec![reduced];
            }
        }
        if let TypeData::Union(union) = &self.checker.ty(t).data {
            let origin = union.origin;
            return match self.written_union_members(t, origin) {
                Some(written) => written,
                None => self.expansion_children(t),
            };
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            let members = self.intersection_members(t);
            let by_name = !self.has_mapped_part(t)
                && members
                    .iter()
                    .all(|member| self.is_plain_object_type(*member));
            return if by_name {
                member_types(self.checker, t)
            } else {
                members
            };
        }
        if let TypeData::Substitution(substitution) = &self.checker.ty(t).data {
            return vec![substitution.base_type];
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return self.expansion_children(t);
        }
        if let Some(arguments) = self.type_arguments_of(t) {
            return arguments;
        }
        if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE) {
            return Vec::new();
        }
        if self.checker.is_generic_mapped_type(t) {
            let mut parts = vec![
                self.checker.get_constraint_type_from_mapped_type(t),
                self.checker.get_template_type_from_mapped_type(t),
            ];
            let name = self.checker.get_name_type_from_mapped_type(t);
            if name.is_some() {
                parts.push(name);
            }
            return parts;
        }
        let mut parts = member_types(self.checker, t);
        // A generic function type is written with its type parameters'
        // bounds and defaults.
        let calls = self
            .checker
            .get_signatures_of_type(t, crate::prelude::SignatureKind::CALL)
            .to_vec();
        for signature in calls {
            for parameter in self.checker.sig(signature).type_parameters.to_vec() {
                let bound = self.checker.get_constraint_of_type_parameter(parameter);
                let default = self.checker.get_default_from_type_parameter(parameter);
                parts.extend([bound, default].into_iter().filter(|part| part.is_some()));
            }
        }
        parts
    }

    /// The types [`Self::expanded_size`] counts below `t`.
    fn expansion_children(&mut self, t: TypeId) -> Vec<TypeId> {
        let checker = &mut *self.checker;
        let (flags, object_flags) = {
            let ty = checker.ty(t);
            (ty.flags, ty.object_flags)
        };
        let alias_arguments = |checker: &crate::prelude::Checker<'_>| {
            checker
                .ty(t)
                .alias
                .as_ref()
                .map(|alias| alias.type_arguments.to_vec())
                .unwrap_or_default()
        };
        match &checker.ty(t).data {
            TypeData::Intersection(intersection) => {
                return intersection.union_or_intersection.types.to_vec();
            }
            TypeData::Union(union) => return union.union_or_intersection.types.to_vec(),
            TypeData::Index(index) => return vec![index.target],
            TypeData::IndexedAccess(access) => return vec![access.object_type, access.index_type],
            TypeData::TemplateLiteral(template) => return template.types.to_vec(),
            TypeData::StringMapping(mapping) => return vec![mapping.target],
            TypeData::Substitution(substitution) => {
                return vec![substitution.base_type, substitution.constraint];
            }
            // A type parameter is read, instantiated and related, through
            // its constraint.
            TypeData::TypeParameter(_) => {
                let constraint = checker.get_constraint_of_type_parameter(t);
                return if constraint.is_nil() {
                    Vec::new()
                } else {
                    vec![constraint]
                };
            }
            TypeData::Conditional(conditional) => {
                let (check, extends) = (conditional.check_type, conditional.extends_type);
                let when_true = checker.get_true_type_from_conditional_type(t);
                let when_false = checker.get_false_type_from_conditional_type(t);
                return vec![check, extends, when_true, when_false];
            }
            _ => {}
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return alias_arguments(checker);
        }
        // (A labelled utility's mapped type is of its arguments, which its
        // constraint and template read; another, a mapped type of the script,
        // of those.)
        if object_flags.intersects(ObjectFlags::MAPPED) {
            let alias = checker.ty(t).alias.as_ref().map(|alias| alias.symbol);
            if let Some(symbol) = alias
                && self.is_viewed_alias(symbol)
            {
                return alias_arguments(&*self.checker);
            }
            let checker = &mut *self.checker;
            let constraint = checker.get_constraint_type_from_mapped_type(t);
            let template = checker.get_template_type_from_mapped_type(t);
            return vec![constraint, template];
        }
        // A reference (an interface's, a class's, an array's instance) is of
        // its type arguments, and an interface or a class of the script of
        // its members too, which the relation reads; the global scope's
        // bodies are fixed, of a size no source makes.
        if object_flags.intersects(ObjectFlags::REFERENCE | ObjectFlags::CLASS_OR_INTERFACE) {
            let mut children = if object_flags.intersects(ObjectFlags::REFERENCE) {
                checker.get_type_arguments(t).to_vec()
            } else {
                Vec::new()
            };
            let symbol = checker.ty(t).symbol;
            if self.is_declared_by_script(symbol) {
                children.extend(member_types(self.checker, t));
            }
            return children;
        }
        if object_flags.intersects(ObjectFlags::ANONYMOUS) {
            let mut children = alias_arguments(checker);
            children.extend(member_types(checker, t));
            return children;
        }
        alias_arguments(checker)
    }

    /// The STC0025 error at `node`, a member read off `left`, where `left`
    /// is of a labelled utility type over a type parameter (or a union that
    /// holds one) that no view reaches (`utility_view`: a union with a
    /// generic member of no base constraint, or a utility related to no
    /// view nor by any member, I-518; one too large to ask of, I-498), and
    /// the
    /// checker resolved the member (a member it did not, the pin's TS2339,
    /// is no view's), with its owner; `None` for any
    /// other read.
    pub(super) fn refuse_unviewed_utility(
        &mut self,
        node: Node,
        left: Node,
    ) -> Option<super::script::Stop> {
        self.refuse_unviewed(node, left, false)
    }

    /// [`Self::refuse_unviewed_utility`], and of an intersection one part of
    /// which is such a utility (`Readonly<T> & any[]` of a `T extends
    /// string[] | string`, narrowed), where every route that reads the
    /// parts' views refused the member already (I-518).
    pub(super) fn refuse_unviewed_utility_part(
        &mut self,
        node: Node,
        left: Node,
    ) -> Option<super::script::Stop> {
        self.refuse_unviewed(node, left, true)
    }

    fn refuse_unviewed(
        &mut self,
        node: Node,
        left: Node,
        parts: bool,
    ) -> Option<super::script::Stop> {
        self.expression_facts(node)?.symbol?;
        let left = super::expressions::skip_parentheses(self.ast, left);
        let recorded = self.expression_facts(left)?.ty;
        if self.utility_view(recorded).is_some() {
            return None;
        }
        let Ok(Some(ty)) = self.lower_type(recorded) else {
            return None;
        };
        let utility = |ty: &Type| {
            // (The tree writes a labelled utility's reference, and a mapped
            // type, only for an application the checker left generic.)
            matches!(ty.without_aliases(), Type::AliasRef { mangled, .. }
                if Labelled::ALL.iter().any(|labelled| *mangled == mangle::prelude(labelled.name())))
                || matches!(ty.without_aliases(), Type::Mapped { .. })
        };
        let holds = match ty.without_aliases() {
            Type::Union(members) => members.iter().any(utility),
            Type::Intersection(members) if parts => members.iter().any(utility),
            _ => utility(&ty),
        };
        if !holds {
            return None;
        }
        let construct = format!(
            "the member `{}` of a utility type over a type parameter",
            self.source_text(node)
        );
        let mut sizes = rustc_hash::FxHashMap::default();
        let note = if self.expanded_size(recorded, 0, &mut sizes) > MAX_VIEW_EXPANSION {
            "the lowering reads a member of such a value through a view the type checker \
             relates it to, and does not ask for one of a type this large written out (an alias \
             applied twice in each of many nested aliases: I-498, owner HRD-002); name the \
             member's type, or the utility of the bound's type"
        } else {
            "the lowering reads a member of such a value through a view the type checker \
             relates it to (the utility at the type parameter's bound, or as TypeScript reads \
             its members), and finds none here (a generic value whose members the type checker \
             knows only by the type parameter, or knows more of than a view names; I-2937, \
             owner INT-430); give the value the utility of the bound's type"
        }
        .to_string();
        Some(self.refuse_with_note(node, &construct, note))
    }

    /// The view, as the tree writes it, of the receiver of the element
    /// access `node`, of a utility type over a type parameter viewed as a
    /// union (`keyed`' `receiver_view`); `None` for any other receiver, and
    /// for a view the tree cannot write (the route that reads it refuses
    /// it).
    pub(super) fn union_view_type(&mut self, node: Node) -> Option<Type> {
        let view = self
            .receiver_view(node)
            .filter(|view| self.checker.ty(*view).flags.intersects(TypeFlags::UNION))?;
        self.lower_type(view).ok().flatten()
    }

    /// Whether the alias `symbol` is one a utility's view looks through for
    /// type parameters: a labelled utility of the prelude, or its
    /// `NonNullable`, as the validator's generic values are
    /// (`is_generic_value`).
    fn is_viewed_alias(&mut self, symbol: SymbolId) -> bool {
        let TypeDeclaration::Declared(entry, package) = self.type_declaration(symbol) else {
            return false;
        };
        Utility::of(entry, package) == Some(Utility::Labelled)
            || entry.mangled_name == mangle::prelude("NonNullable")
    }

    /// Whether the checker left `t` unevaluated: a type operator over a
    /// type parameter (a conditional type, a generic mapped type, `keyof
    /// T`, `T[K]`, `T & {}`), which a utility type applied to a type
    /// parameter is.
    fn is_deferred(&mut self, t: TypeId) -> bool {
        let (flags, object_flags) = {
            let ty = self.checker.ty(t);
            (ty.flags, ty.object_flags)
        };
        if flags.intersects(
            TypeFlags::CONDITIONAL
                | TypeFlags::SUBSTITUTION
                | TypeFlags::INDEX
                | TypeFlags::INDEXED_ACCESS
                | TypeFlags::TYPE_PARAMETER,
        ) {
            return true;
        }
        if flags.intersects(TypeFlags::OBJECT) && object_flags.intersects(ObjectFlags::MAPPED) {
            return self.checker.is_generic_mapped_type(t);
        }
        if flags.intersects(TypeFlags::INTERSECTION)
            && let TypeData::Intersection(intersection) = &self.checker.ty(t).data
        {
            let members = intersection.union_or_intersection.types.clone();
            return members.iter().any(|member| {
                self.checker
                    .ty(*member)
                    .flags
                    .intersects(TypeFlags::TYPE_VARIABLE)
            });
        }
        false
    }

    /// A string mapping the checker left unevaluated: `Uppercase<string>`
    /// is the prelude's alias applied to `string`, a string
    /// (upstream's `Alias { Uppercase, [string], ty: string }`), and one
    /// over a type parameter the reference to the alias.
    pub(super) fn lower_string_mapping(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let (symbol, target) = {
            let ty = self.checker.ty(t);
            let TypeData::StringMapping(mapping) = &ty.data else {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            };
            (ty.symbol, mapping.target)
        };
        if symbol.is_nil() {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        let name = self.ast.names.text(&self.checker.sym(symbol).name);
        let Some(name) = STRING_MAPPINGS.iter().find(|mapping| **mapping == name) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        self.charge_nodes(walk, 1)?;
        let operand = self.lower_type_within(target, depth.saturating_add(1), walk)?;
        // Over a type parameter, in any form (`S & string`,
        // `Lowercase<S>`), the back end instantiates the application.
        if self.checker.could_contain_type_variables(target) {
            return Ok(Type::alias_ref(
                Package::prelude(),
                *name,
                mangle::prelude(name),
                vec![operand],
            ));
        }
        // Over `string`, another mapping of it (`Uppercase<Lowercase<string>>`,
        // a different set: "ß" lowercases to itself and uppercases to "SS") or
        // a pattern (`` `${number}` ``), a set of strings the label names.
        Ok(Type::alias_ty(
            Package::prelude(),
            *name,
            mangle::prelude(name),
            vec![operand],
            Box::new(Type::String),
        ))
    }

    /// An enum of the global scope, or one of its members: the contract's
    /// `NumberEnum` or `StringEnum`, a member with its value. The one
    /// member of an enum has the enum's own type, in TypeScript as in the
    /// contract (`with_enum_member`), and so has the member of an enum whose
    /// members are all of one value.
    pub(super) fn lower_enum_type(&mut self, t: TypeId) -> Lowered {
        let (flags, symbol) = {
            let ty = self.checker.ty(t);
            (ty.flags, ty.symbol)
        };
        if symbol.is_nil() {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        // The enum's own type is a union of its members, or, of an enum
        // with a computed member, a type of its own; a member's is a
        // literal type whose symbol is the member.
        let member = flags.intersects(TypeFlags::LITERAL) && !flags.intersects(TypeFlags::UNION);
        let enum_symbol = if member {
            self.checker.sym(symbol).parent
        } else {
            symbol
        };
        let whole = self.enum_of(enum_symbol)?;
        // `NaN` twice (I-609): the declared type is the one member's type.
        if !member
            || self.checker.get_declared_type_of_symbol(enum_symbol)
                == self.checker.get_regular_type_of_literal_type(t)
        {
            return Ok(whole);
        }
        let TypeData::Literal(literal) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let value = match literal.value.as_ref() {
            // The value the enum holds: TypeScript writes a member of `-0`
            // as `0` (`declarations`).
            Some(LiteralValue::Number(number)) => {
                EnumValue::Number(LiteralF64(if number.0 == 0.0 { 0.0 } else { number.0 }))
            }
            Some(LiteralValue::String(text)) => {
                EnumValue::String(crate::sources::literal_text(text))
            }
            Some(LiteralValue::Bool(_) | LiteralValue::PseudoBigInt(_)) | None => {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
        };
        let TypeDeclaration::Declared(entry, _) = self.type_declaration(enum_symbol) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let members = match &entry.kind {
            TypeKind::NumberEnum { variants, .. } => variants.len(),
            TypeKind::StringEnum { variants, .. } => variants.len(),
            TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. } => {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
        };
        let name = literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
        Ok(whole.with_enum_member(&name, value, members))
    }

    /// The enum that `symbol` declares in the global scope.
    fn enum_of(&mut self, symbol: SymbolId) -> Lowered {
        if symbol.is_nil() {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        match self.type_declaration(symbol) {
            TypeDeclaration::Declared(entry, package) => match &entry.kind {
                TypeKind::NumberEnum { .. } => Ok(Type::number_enum(
                    Package(package.to_string()),
                    entry.name.clone(),
                    entry.mangled_name.clone(),
                )),
                TypeKind::StringEnum { .. } => Ok(Type::string_enum(
                    Package(package.to_string()),
                    entry.name.clone(),
                    entry.mangled_name.clone(),
                )),
                TypeKind::Interface { .. } | TypeKind::Alias { .. } | TypeKind::Class { .. } => {
                    Err(Outside::Unexpressed(Cause::Unnamed).into())
                }
            },
            TypeDeclaration::Script => Err(Outside::ScriptDeclaration.into()),
            TypeDeclaration::View(_) | TypeDeclaration::Unrendered => {
                Err(Outside::Unexpressed(Cause::Unnamed).into())
            }
        }
    }

    /// The interface or class that the object type `t` of the symbol
    /// `symbol` is, with the type arguments `arguments` of a reference to
    /// a generic one: the contract's reference by mangled name.
    ///
    /// `t` is the named type when it is the declared type of the symbol or
    /// an instantiation of it. A symbol may name a value too (a function
    /// and an interface of one name, a class and its constructor): the
    /// type of that value has the symbol and is no reference to the type.
    pub(super) fn lower_named_type(
        &mut self,
        t: TypeId,
        symbol: SymbolId,
        arguments: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        if symbol.is_nil() {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        let (entry, package) = match self.type_declaration(symbol) {
            TypeDeclaration::Declared(entry, package) => (entry, package),
            TypeDeclaration::Script => return Err(Outside::ScriptDeclaration.into()),
            TypeDeclaration::View(collection) => {
                return self.lower_view(collection, arguments, depth, walk);
            }
            TypeDeclaration::Unrendered => {
                if self.is_arguments_type(t) {
                    return Err(Outside::ArgumentsObject.into());
                }
                if self.is_template_strings_type(t) {
                    return Err(Outside::TemplateStrings.into());
                }
                let name = literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
                return Err(if self.library.unsupplied(&name).is_some() {
                    Outside::Unsupplied(symbol)
                } else if self.library.circular(&name).is_some() {
                    Outside::Circular(symbol)
                } else {
                    Outside::Unexpressed(Cause::Unnamed)
                }
                .into());
            }
        };
        let generics = match &entry.kind {
            TypeKind::Interface { generics, .. } | TypeKind::Class { generics, .. } => {
                generics.names.len()
            }
            // The interface the internal file declares in the place of the
            // prelude's alias of a read-only collection (`type
            // ReadonlyMap<K, V> = readonly Map<K, V>`).
            TypeKind::Alias { .. } => {
                return self.lower_view_alias(entry, arguments, depth, walk);
            }
            TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
        };
        // The checker's reference lists the type's own `this` type after
        // its type arguments.
        let Some(arguments) = arguments.get(..generics) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        if !self.is_instance_of_declared(t, symbol) {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        self.note_declaration(entry, symbol);
        let args = self.lower_types_within(arguments, depth.saturating_add(1), walk)?;
        let package = Package(package.to_string());
        Ok(match &entry.kind {
            // The prelude's byte array is a type of its own in the
            // contract.
            TypeKind::Interface { .. } if is_prelude_byte_array(entry) => Type::Uint8Array,
            TypeKind::Interface { .. } => {
                let reference = Type::interface_ref(
                    package,
                    entry.name.clone(),
                    entry.mangled_name.clone(),
                    args,
                );
                // Kept for the interface's runtime test, which asks the
                // checker what satisfies this instance (`interfaces`).
                self.note_interface_instance(&reference, t);
                reference
            }
            TypeKind::Class { .. } => {
                let reference = Type::class_ref(
                    package,
                    entry.name.clone(),
                    entry.mangled_name.clone(),
                    args,
                );
                // Kept for the class tables, which read the fields of
                // this instance (`runtime_tests`).
                self.note_interface_instance(&reference, t);
                reference
            }
            // A defence: these returned above.
            TypeKind::Alias { .. } | TypeKind::NumberEnum { .. } | TypeKind::StringEnum { .. } => {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
        })
    }

    /// Whether `t` is the declared type of `symbol` or an instantiation of
    /// it. A defence: the checker makes a class's or an interface's type
    /// for its declaration only, and the type of a value of the same name
    /// is an anonymous object type, which is lowered by its structure.
    fn is_instance_of_declared(&mut self, t: TypeId, symbol: SymbolId) -> bool {
        let declared = self.checker.get_declared_type_of_symbol(symbol);
        if declared == t {
            return true;
        }
        match &self.checker.ty(t).data {
            TypeData::TypeReference(reference) => reference.object.target == declared,
            _ => false,
        }
    }

    /// The prelude's alias `entry` of a read-only collection, applied to
    /// `arguments`: the alias's label over the read-only view of the
    /// collection, as upstream writes a reference to the alias. The
    /// alias's body names the collection with the alias's own type
    /// parameters, in their order.
    fn lower_view_alias(
        &mut self,
        entry: &'l TypeSymbol,
        arguments: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let TypeKind::Alias { generics, ty, .. } = &entry.kind else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let Type::Readonly(viewed) = ty else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        // `Map` and `Set` are classes since SUB-489.
        let (Type::InterfaceRef {
            mangled,
            package,
            name,
            args: parameters,
        }
        | Type::ClassRef {
            mangled,
            package,
            name,
            args: parameters,
        }) = &**viewed
        else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let in_order = parameters.len() == generics.names.len()
            && parameters
                .iter()
                .zip(&generics.names)
                .all(|(parameter, name)| matches!(parameter, Type::TypeVar(var) if var == name));
        let Some(arguments) = arguments.get(..generics.names.len()).filter(|_| in_order) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        // The label, the view and the collection are three nodes; the
        // arguments are written under the label and under the collection.
        self.charge_nodes(walk, 2)?;
        let args = self.lower_types_within(arguments, depth.saturating_add(3), walk)?;
        let copies = self.lower_types_within(arguments, depth.saturating_add(3), walk)?;
        let collection = match &**viewed {
            Type::ClassRef { .. } => {
                Type::class_ref(package.clone(), name.clone(), mangled.clone(), copies)
            }
            _ => Type::interface_ref(package.clone(), name.clone(), mangled.clone(), copies),
        };
        // The collection's own instance, for its runtime test.
        self.note_collection_instance(&collection, name, arguments);
        Ok(Type::alias_ty(
            Package::prelude(),
            entry.name.clone(),
            entry.mangled_name.clone(),
            args,
            Box::new(Type::Readonly(Box::new(collection))),
        ))
    }

    /// A read-only view of the prelude's `collection` (`ReadonlyMap<K,
    /// V>`, which the internal file declares as an interface of its own):
    /// the contract's `Readonly` of the collection.
    fn lower_view(
        &mut self,
        collection: &'static str,
        arguments: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let Some(entry) = self.library.prelude_type(collection) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        // `Map` and `Set` are classes since SUB-489.
        let (TypeKind::Interface { generics, .. } | TypeKind::Class { generics, .. }) = &entry.kind
        else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let Some(arguments) = arguments.get(..generics.names.len()) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        // The view and the collection are two nodes.
        self.charge_nodes(walk, 1)?;
        let args = self.lower_types_within(arguments, depth.saturating_add(2), walk)?;
        let reference = if matches!(entry.kind, TypeKind::Class { .. }) {
            Type::class_ref(
                Package::prelude(),
                entry.name.clone(),
                entry.mangled_name.clone(),
                args,
            )
        } else {
            Type::interface_ref(
                Package::prelude(),
                entry.name.clone(),
                entry.mangled_name.clone(),
                args,
            )
        };
        // The collection's own instance, for its runtime test.
        self.note_collection_instance(&reference, collection, arguments);
        Ok(Type::Readonly(Box::new(reference)))
    }
}

impl Lowerer<'_, '_> {
    /// Whether the checker's type `t` is the prelude's `Uint8Array`, which
    /// the contract holds as a type of its own (`Type::Uint8Array`).
    pub(super) fn is_byte_array_type(&mut self, t: TypeId) -> bool {
        let symbol = self.checker.ty(t).symbol;
        if symbol.is_nil() {
            return false;
        }
        matches!(
            self.type_declaration(symbol),
            TypeDeclaration::Declared(entry, _) if is_prelude_byte_array(entry)
        )
    }
}

/// Whether `entry` is the prelude's `Uint8Array`.
fn is_prelude_byte_array(entry: &TypeSymbol) -> bool {
    entry
        .mangled_name
        .as_str()
        .strip_prefix(mangle::PRELUDE_PACKAGE)
        .and_then(|rest| rest.strip_prefix(mangle::SEP))
        == Some("Uint8Array")
}

/// `arguments`, the label arguments of an application of the alias
/// `entry` (`None` at a parameter its body does not name), with each
/// `None` the parameter's bound at the arguments that are known
/// (`lower_label_arguments`). A bound that names another such parameter
/// is written once that one is (a fixed point, in at most a pass per
/// parameter: TypeScript forbids circular bounds); one still unwritten
/// after that, or of no bound, is `unknown`.
fn at_unnamed_parameters(entry: &TypeSymbol, arguments: Vec<Option<Type>>) -> Vec<Type> {
    let (names, bounds): (&[String], Option<&std::collections::BTreeMap<String, Type>>) =
        match &entry.kind {
            TypeKind::Alias { generics, .. } => (&generics.names, Some(&generics.constraints)),
            _ => (&[], None),
        };
    let parameters: rustc_hash::FxHashSet<&str> = names.iter().map(String::as_str).collect();
    let mut written = arguments;
    for _ in 0..written.len() {
        let mut grown = false;
        for index in 0..written.len() {
            if written.get(index).is_some_and(Option::is_some) {
                continue;
            }
            let Some(name) = names.get(index) else {
                continue;
            };
            let Some(bound) = bounds.and_then(|bounds| bounds.get(name)) else {
                continue;
            };
            let known: rustc_hash::FxHashMap<&str, &Type> = names
                .iter()
                .zip(&written)
                .filter_map(|(name, argument)| Some((name.as_str(), argument.as_ref()?)))
                .collect();
            if names_unknown_parameter(bound, &known, &parameters) {
                continue;
            }
            let at = with_type_vars(bound, &known, &parameters, 0).unwrap_or(Type::Unknown);
            if let Some(slot) = written.get_mut(index) {
                *slot = Some(at);
                grown = true;
            }
        }
        if !grown {
            break;
        }
    }
    written
        .into_iter()
        .map(|argument| argument.unwrap_or(Type::Unknown))
        .collect()
}

/// Whether `ty` names a type variable of `parameters` that `known` has no
/// argument for. Iterative: a type nests as deep as its limits allow.
fn names_unknown_parameter(
    ty: &Type,
    known: &rustc_hash::FxHashMap<&str, &Type>,
    parameters: &rustc_hash::FxHashSet<&str>,
) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::TypeVar(name) = ty
            && parameters.contains(name.as_str())
            && !known.contains_key(name.as_str())
        {
            return true;
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    false
}

/// `ty` with each type variable of `parameters` written as its argument in
/// `known`, or `unknown`. `None` past the type depth (a bound is lowered
/// within it, so a defence).
fn with_type_vars(
    ty: &Type,
    known: &rustc_hash::FxHashMap<&str, &Type>,
    parameters: &rustc_hash::FxHashSet<&str>,
    depth: u32,
) -> Option<Type> {
    if let Type::TypeVar(name) = ty
        && parameters.contains(name.as_str())
    {
        return Some(
            known
                .get(name.as_str())
                .map_or(Type::Unknown, |argument| (*argument).clone()),
        );
    }
    if depth > submilli_front_end::compiler_limits::MAX_TYPE_DEPTH {
        return None;
    }
    submilli_front_end::type_size::map_children(ty, |child| {
        with_type_vars(child, known, parameters, depth.saturating_add(1)).ok_or(())
    })
    .ok()
}

impl Lowerer<'_, '_> {
    /// Whether the declaration of the alias `symbol` names the alias
    /// inside its own body (a type reference whose name the checker
    /// resolves to it): asked once per alias, by a walk of its
    /// declaration with a work list.
    fn alias_names_itself(&mut self, symbol: SymbolId) -> bool {
        if let Some(names) = self.aliases_naming_themselves.get(&symbol) {
            return *names;
        }
        let ast = self.ast;
        let declarations = self.checker.sym(symbol).declarations.clone();
        let mut pending: Vec<Node> = declarations
            .iter()
            .filter(|declaration| declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration)
            .map(|declaration| declaration.type_(ast))
            .collect();
        let mut names = false;
        while let Some(node) = pending.pop() {
            if node.is_nil() {
                continue;
            }
            if node.kind(ast) == SyntaxKind::TypeReference
                && self
                    .checker
                    .get_symbol_at_location(node.type_name(ast), true)
                    == symbol
            {
                names = true;
                break;
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        self.aliases_naming_themselves.insert(symbol, names);
        names
    }
}
