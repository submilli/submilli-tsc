//! The validator of a produced typed AST (`docs/runtime-contract.md` §2.7:
//! the back end checks the tree's height but assumes the rest). Before the
//! lowering returns a tree, this checks what the back end's phases rely on
//! and the first lowering (D-154) could get wrong:
//!
//! - every id names a node of its arena, a node's children come before it
//!   in their arena, and no node has two parents, so a walk of the tree
//!   ends and visits each node once;
//! - each node is of a kind the lowering produces, in the form it
//!   produces it: `null` and `undefined` are of their own types, but for
//!   the placeholder of what an error covers, `null` typed `Error`, in a
//!   tree with errors only (INT-026); a cast
//!   is a view through a bound, or one a script wrote (of its type, its
//!   check none or that type), or the view of an optional chain's held
//!   value in the branch its test proved it present; an array is the
//!   packed rest arguments, the last argument of a call of a function or
//!   method of the global scope that packs them, and such a call has one;
//!   a generic method call boxes an argument or its result; a result
//!   cast is to the call's type; no call has a type predicate; a
//!   narrowed read is the read of a local or a global at its declared
//!   type, cast to the read's type and read back through a binding of
//!   its own; a `typeof` test is a boolean; a value after an effect
//!   is the `false` of a `typeof` test no value passes; and a `delete` is
//!   a boolean, of a field its receiver's object type declares optional
//!   where it is of one;
//! - a local is read or assigned only in its scope: a parameter of its
//!   function or closure, a closure's own name, or a `let` or `const` of
//!   an enclosing block declared before, or, from a closure, declared
//!   anywhere in a block around the closure (CD-014, INT-040);
//! - a closure is of the plain function type of its signature, its
//!   parameters each a required name, with nothing captured yet; it
//!   lists the type parameters in scope; its side tables name closures
//!   of the tree: a function expression's or an object literal's
//!   method's receiver is `unknown` (INT-039); a
//!   nested function's closure is assigned to the `let` of its name, and
//!   that `let` first holds a placeholder of an empty body
//!   (`placeholder_closures`);
//! - a global or function reference names a global or function of the
//!   tree, or a value or function of the global scope the lowering read
//!   ([`Externals`]), a method call a method and a property read a property
//!   it read there, and a call passes one argument per parameter,
//!   a generic call one type argument per type parameter too;
//! - every expression's type has its runtime test, and the type of every
//!   expression and declaration that is structural (an object, an array,
//!   a tuple, a union) its shape;
//! - a call's authored arguments are expressions of the tree;
//! - `break` and `continue` are inside a `while` of their own function
//!   or closure, `return` inside a function or a closure, and a local
//!   declaration inside one or inside a block.
//!
//! A tree that fails is an internal failure: a defect of the lowering,
//! reported once, with nothing published.

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;
use submilli_front_end::FieldNarrowingTest;
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::narrowing::{
    BindingId, LiteralValue, PathElem, ReferencePath, cast_info_for,
};
use submilli_front_end::typed_ast::{
    ClosureBody, ExportKind, Intrinsic, PostfixTarget, TypedArrayElement, TypedClassAccessor,
    TypedClassDecl, TypedExprKind, TypedInterfaceMember, TypedObjectFieldOrigin,
    TypedObjectFieldSource, TypedObjectMember, TypedParam, TypedStmtKind, TypedTypeAliasDecl,
    TypedTypeDecl, TypeofTagKind,
};
use submilli_front_end::types::{EnumValue, LiteralF64, TupleType};
use submilli_front_end::{
    BinOp, EnumVariantPayload, ExprId, GenericParameters, Ident, MangledName, Member, MemberKey,
    PredicateKind, Shape, Span, StmtId, Type, TypePredicate, TypedAst, TypedSwitchCase,
    TypedSwitchValue, UnmatchedCases, mangle,
};

use super::elements::unlabeled;
use super::held_generics::{HeldGenerics, held_generics};
use super::kept_memory::{BYTES_PER_STEP, bytes_of, failure_of_budget};
use super::module_set::ModuleSet;
use super::overload_sets::{function_types, is_generic_overload_set};
use super::script::MAX_TYPED_HEIGHT;
use crate::ast::Ast;

/// The member an interface call goes through, owned: upstream's
/// `MemberKey`, by which a method named `@call` and the call signature are
/// two keys.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum MethodKey {
    Named(String),
    Call,
    Construct,
}

impl From<MemberKey<'_>> for MethodKey {
    fn from(key: MemberKey<'_>) -> Self {
        match key {
            MemberKey::Named(name) => MethodKey::Named(name.to_string()),
            MemberKey::Call => MethodKey::Call,
            MemberKey::Construct => MethodKey::Construct,
        }
    }
}

/// What a tree names outside itself: the values, functions, methods and
/// properties of the global scope the lowering read from their
/// declarations, with what each function and method takes. A name has
/// one declaration: a caller's that give one name to two are rejected
/// before the scope is built (`global_scope::check_well_formed`, I-081).
#[derive(Debug, Default)]
pub(super) struct Externals {
    pub(super) values: BTreeSet<MangledName>,
    pub(super) functions: BTreeMap<MangledName, BTreeSet<Arity>>,
    /// The functions of the virtual packages called (`VirtualCall`, by
    /// the package's name and the function's), with the arities they
    /// were called at, as `functions`.
    pub(super) virtual_functions: BTreeMap<(String, String), BTreeSet<Arity>>,
    /// The functions of the global scope read as values (`FunctionRef`,
    /// INT-052): a package's function, a namespace's, and a method of an
    /// interface of static dispatch (`<iface>#<name>`, upstream's
    /// `namespace_method_as_value`).
    pub(super) function_values: BTreeSet<MangledName>,
    /// Of a generic function of the global scope, the declared slots of its
    /// `[]` defaults that name its type parameters (INT-050): a call that
    /// leaves one out splices `[]` of that slot.
    pub(super) generic_defaults: BTreeMap<MangledName, Vec<Option<Type>>>,
    /// By declaring interface and member.
    pub(super) methods: BTreeMap<(MangledName, MethodKey), BTreeSet<Arity>>,
    /// The properties read through a getter, by declaring interface and
    /// name.
    pub(super) properties: BTreeSet<(MangledName, String)>,
    /// The properties read as constants (of an interface of static
    /// dispatch), by declaring interface and name: the lowering reads one
    /// by the plain read, never as a part of a chain.
    pub(super) constants: BTreeSet<(MangledName, String)>,
    /// The properties read as fields (of an interface dispatched through
    /// a vtable), by name: a field read names no interface.
    pub(super) fields: BTreeSet<String>,
    /// The properties written by name (INT-030), by the receiver's type
    /// and the name: a member every value has (`o.toString`), which the
    /// receiver's type does not declare, or a writable property of an
    /// interface of the global scope, which the back end writes through
    /// its setter.
    pub(super) written: BTreeSet<(Type, String)>,
    /// The properties of the global scope's classes' instances read by
    /// name (`classes`, INT-024), by the class that declares each and its
    /// name: a field read of an instance of the class or of a class that
    /// extends it.
    pub(super) class_fields: BTreeSet<(MangledName, String)>,
    /// The members of every object (`Object`'s interface) written on an
    /// instance of a class of the tree, by the class and the name: the
    /// instance's own property over the prototype's member (`classes`'
    /// `refuse_undeclared_class_write`, CD-022 (2)).
    pub(super) own_properties: BTreeSet<(MangledName, String)>,
    /// The accessor halves of a class not of the tree (a package's, or
    /// one of the global scope, `Map`'s `size`) called through `super` in
    /// a class of the tree (`inheritance`'s `lower_super_get`,
    /// `super_written`), by the class, the name and whether the getter:
    /// its declaration's accessor, which the back end imports with the
    /// class.
    pub(super) super_accessors: BTreeSet<(MangledName, String, bool)>,
    /// The classes of the global scope read as values (`classes`'
    /// `lower_class_value`, the contract's `ClassValue`, INT-071).
    pub(super) class_values: BTreeSet<MangledName>,
    /// The built-in classes whose statics are the members of the interface
    /// their constructor's value is declared at, by the class, where a class
    /// that extends one reads or calls such a static (`host_statics`).
    pub(super) constructor_interfaces: BTreeMap<MangledName, MangledName>,
    /// The classes of the global scope whose prototype's `toString`, which
    /// no class of the chain declares, a `super.toString()` calls
    /// (`inheritance`'s `lower_super_error_to_string`, CD-021 (c)).
    pub(super) prototype_to_strings: BTreeSet<MangledName>,
    /// The global scope's classes an `instanceof` names (`classes`), or
    /// a class of the script extends, directly or through others
    /// (`inheritance`).
    pub(super) classes: BTreeSet<MangledName>,
    /// The class each of those a class of the script extends extends, by
    /// their mangled names (`inheritance`): a chain past the tree's
    /// classes.
    pub(super) class_parents: BTreeMap<MangledName, MangledName>,
    /// The count of type parameters of each class of `classes`.
    pub(super) class_generics: BTreeMap<MangledName, usize>,
    /// The class's instance that bounds a generic form that is no type
    /// parameter (`T & {}`, `O["s"]`), where a dispatch by class reads its
    /// values so (`dispatch`'s `bound_instance`, I-598), by the temporary
    /// that holds them: two functions' forms of one text have bounds of
    /// their own.
    pub(super) instance_bounds: BTreeMap<String, BTreeMap<Type, Type>>,
    /// The members of the global scope's enums read, by the enum's
    /// mangled name and the member's name, with their values.
    pub(super) enum_members: BTreeMap<(MangledName, String), EnumValue>,
    /// The union of the values of each enum a checked cast names, by its
    /// mangled name: a script's own is held to its declaration.
    pub(super) enum_values: BTreeMap<MangledName, Type>,
    /// The casts a script wrote (`x as T`, `<T>x`; `casts`, INT-023):
    /// which no other form of `Cast` the lowering makes is.
    pub(super) casts: BTreeSet<ExprId>,
    /// The views of a value cast by its members as the cast's type
    /// (`member_casts`, I-711), with no check: its steps tested it.
    pub(super) member_casts: BTreeSet<ExprId>,
    /// The casts of an operand to the operator's type, which the operand has
    /// (`stale_reads`' `lower_held_to_type`), with no check of the tree's:
    /// the back end tests the value where it may have changed since its type
    /// was found.
    pub(super) held_types: BTreeSet<ExprId>,
    /// The values that may be one TypeScript rules out, each the value of a
    /// `Cast` to the type of the place it goes to (`ruled_out`'s
    /// `lower_at_its_place`).
    pub(super) wider_values: BTreeSet<ExprId>,
    /// The calls of a member through a cast to a type its own is
    /// assignable to, each viewed as the cast's result (`expressions`'
    /// `lower_cast_viewed_call`, I-340): the value of a `Cast` that the
    /// script's cast proves.
    pub(super) cast_calls: BTreeSet<ExprId>,
    /// The values of the optional chains whose `?.`s all find one, each viewed
    /// as the chain's type (`chains`' `lower_untested_chain`): the value of a
    /// `Cast`.
    pub(super) widened_chains: BTreeSet<ExprId>,
    /// The checked casts whose target holds an intersection with a generic
    /// mapped type, each with the target by the members TypeScript knows,
    /// which its check tests (`casts`' `tested_by_members`).
    pub(super) checks_by_members: BTreeMap<ExprId, Type>,
    /// The keys a `for…in` over a generic object iterates, each viewed as an
    /// array of the key's type (`loops`' `loop_keys`): the value of a `Cast`.
    pub(super) loop_keys: BTreeSet<ExprId>,
    /// The views of a `this` in a branch no value reaches whose place only
    /// the intersection of its class and the classes it is narrowed to
    /// fits (`receivers`' `UnreachedThis::Checked`, I-448): each the view
    /// of `this` as an instance of a class its class neither is nor
    /// extends nor is extended by, which no instance of the class is
    /// (D-545), and the value of a `Cast` to the use's type, with its check
    /// or, of a type with a part the back end does not test, none.
    pub(super) unreached_casts: BTreeSet<ExprId>,
    /// The checks of the inherited static that a class's own static field
    /// reads before its initializer has run, where the field narrows it
    /// (`static_shadows`' `checked_inherited_return`, O-163, I-422): each a
    /// `Cast` of the held inherited value to the field's type, with its
    /// check, in the own property's getter.
    pub(super) narrowed_statics: BTreeSet<ExprId>,
    /// The setters of the static accessors of the global scope's classes
    /// a write calls (CD-038, `static_copies`' `called_static_function`): a
    /// write's value is the call's argument, as a setter's of the tree.
    pub(super) static_setters: BTreeSet<MangledName>,
    /// The object literals and rests built by name as `{}` of a generic value
    /// that the tree types as an object type (an intersection with a generic
    /// mapped type too large to write out, I-613; the rest of a narrowed
    /// `this` whose class's member is typed by its `this`, `pattern_rests`,
    /// I-476), whose fields are found at run time: each the value of a `Cast`
    /// to that object type with no check, as a generic literal is viewed as
    /// its own type.
    pub(super) generic_objects: BTreeSet<ExprId>,
    /// The tuples packed for a rest parameter of a union of which the
    /// arguments are of no one member, each viewed as the union
    /// (`spreads`' `view_packed`, I-250, D-479): the value of a `Cast`
    /// that TypeScript's assignability of the arguments to the union
    /// proves.
    pub(super) packed_views: BTreeSet<ExprId>,
    /// The held field functions of a dispatched call through a cast that
    /// passes arguments past the member's parameters, each viewed as the
    /// cast's signature's function type (`dispatch`'s `cast_field_view`,
    /// I-416): the value of a `Cast` that TypeScript's assignability of
    /// the member's type to the cast's proves.
    pub(super) cast_field_views: BTreeSet<ExprId>,
    /// The views of a dispatch's held receiver as the arrays or the byte
    /// arrays of a group TypeScript's types say are ones (`dispatch`'s
    /// `view`): `unknown[]` of an interface over an array, whose
    /// declaration the tree's type only names, where no test of the
    /// chain is left to prove it (INT-131).
    pub(super) kind_views: BTreeSet<ExprId>,
}

/// Where an expression is in its parent, for the nodes the lowering makes
/// itself and puts in one place only.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// An argument of a call into the global scope or of an intrinsic:
    /// where an omitted argument's default is spliced (`null`,
    /// `undefined`).
    Argument,
    /// The last argument of a call into the global scope that packs its
    /// rest arguments: the array literal.
    RestArgument,
    /// The receiver of a member read or of a method call: where a value
    /// is viewed through its type parameter's bound (`Cast`).
    Receiver,
    /// An operand of an arithmetic, bitwise or relational operator: where a value of a
    /// type parameter is viewed through its bound (`expressions`' numeric
    /// operand, I-193, INT-042).
    Operand,
    /// The callee of a `CallClosure`: where a value of a type parameter is
    /// viewed through its bound, and a value of a union of function types
    /// as the function type of the call's signature (`callees`, INT-042).
    Callee,
    /// The `inner` of a `Narrowed`: the read of its binding.
    NarrowedRead,
    /// The iterated value of a `for…of`: where a value of a type parameter
    /// is viewed through its bound (`loops`, INT-022).
    Iterated,
    /// The index of an element read or write: where a key that names a
    /// number is that number after the key (`EffectThen`, INT-019).
    ElementIndex,
    /// The value of an `InstantiateFunction`: where a value of a type
    /// parameter whose bound is a generic function type is viewed through
    /// it (`generic_values`' instantiation expression, I-414).
    Instantiated,
    /// Any other place.
    Other,
}

/// What a function or method of the global scope takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Arity {
    /// One argument per parameter.
    pub(super) params: usize,
    /// Whether the last argument is the packed rest arguments, an array
    /// literal.
    pub(super) packs_rest: bool,
    /// How many type arguments a call passes: a generic function's or a
    /// generic class's constructor's type parameters, and a method's own
    /// where its calls pass them.
    pub(super) type_arguments: usize,
    /// Whether a call carries a predicate: the callee is a type guard or
    /// an assertion.
    pub(super) predicate: bool,
    /// Whether the last parameter's default is `[]`, which a call that
    /// leaves it out splices as an array literal (INT-037).
    pub(super) defaults_to_array: bool,
}

/// A function of the tree as its calls must name it.
#[derive(Clone, Copy)]
struct Callee {
    params: usize,
    type_parameters: usize,
    /// Whether it is a type guard or an assertion.
    predicate: bool,
}

/// What a call into the global scope passes beside its arguments.
#[derive(Clone, Copy)]
struct Passed<'t> {
    type_arguments: usize,
    predicate: bool,
    /// The declared slots of the callee's `[]` defaults that name its type
    /// parameters (a generic function of a package, INT-050), by position:
    /// what a spliced default of a call that leaves one out is of.
    generic_defaults: &'t [Option<Type>],
}

/// Checks the tree `typed_ast`, which names `externals` outside itself
/// (see the module documentation).
///
/// # Errors
///
/// An internal failure naming the first defect found.
pub(super) fn validate(
    typed_ast: &TypedAst,
    externals: &Externals,
    modules: &ModuleSet,
    with_errors: bool,
    ast: &Ast,
) -> Result<(), CompilerFailure> {
    let globals: BTreeSet<&MangledName> = typed_ast
        .globals
        .iter()
        .map(|global| &global.mangled_name)
        .collect();
    let functions: BTreeMap<&MangledName, Callee> = typed_ast
        .functions
        .iter()
        .map(|function| {
            let callee = Callee {
                params: function.params.len(),
                type_parameters: function.generics.names.len(),
                predicate: function.type_predicate.is_some(),
            };
            (&function.mangled_name, callee)
        })
        .collect();
    if globals.len() != typed_ast.globals.len() || functions.len() != typed_ast.functions.len() {
        return Err(invalid("two globals or two functions share a mangled name"));
    }
    exports_are_held(typed_ast, modules, &globals, &functions)?;
    interfaces_extend_no_cycle(typed_ast, modules)?;
    widened_reads_are_written_with_undefined(typed_ast)?;
    let generic_rest = typed_ast
        .functions
        .iter()
        .filter_map(|function| {
            let rest = function.params.last().filter(|param| param.rest)?;
            Some((&function.mangled_name, &rest.ty))
        })
        .collect();
    let mut validator = Validator {
        ast,
        typed_ast,
        enums: declared_enums(typed_ast, modules),
        type_parameters: BTreeSet::new(),
        type_parameter_bounds: BTreeMap::new(),
        in_scope_types: BTreeSet::new(),
        globals,
        functions,
        function_params: typed_ast
            .functions
            .iter()
            .map(|function| (&function.mangled_name, function.params.as_slice()))
            .collect(),
        result_type: None,
        this_class: None,
        this_declaration: None,
        in_constructor: false,
        class_parents: typed_ast
            .types
            .iter()
            .filter_map(|declaration| match declaration {
                TypedTypeDecl::Class(class) => class
                    .extends
                    .as_ref()
                    .map(|extends| (&class.mangled_name, &extends.parent)),
                _ => None,
            })
            .collect(),
        private_statics: private_statics(typed_ast),
        class_declarations: typed_ast
            .types
            .iter()
            .filter_map(|declaration| match declaration {
                TypedTypeDecl::Class(class) => Some((&class.mangled_name, class)),
                _ => None,
            })
            .collect(),
        private_members: typed_ast
            .types
            .iter()
            .filter_map(|declaration| match declaration {
                TypedTypeDecl::Class(class) => Some(class),
                _ => None,
            })
            .flat_map(|class| {
                let owner = &class.mangled_name;
                let methods = class
                    .methods
                    .iter()
                    .filter(|method| method.private_name)
                    .map(move |method| (owner, method.name.name.as_str(), true));
                let fields = class
                    .fields
                    .iter()
                    .filter(|field| field.private_name)
                    .map(move |field| (owner, field.name.name.as_str(), false));
                let accessors = class
                    .accessors
                    .iter()
                    .filter(|accessor| accessor.private_name())
                    .map(move |accessor| (owner, accessor.name().name.as_str(), false));
                methods.chain(fields).chain(accessors)
            })
            .collect(),
        class_properties: typed_ast
            .types
            .iter()
            .filter_map(|declaration| match declaration {
                TypedTypeDecl::Class(class) => Some((
                    &class.mangled_name,
                    // (A private name is no property: no read by name finds
                    // it, `private_access`.)
                    class
                        .fields
                        .iter()
                        .filter(|field| !field.private_name)
                        .map(|field| field.name.name.as_str())
                        .chain(
                            class
                                .accessors
                                .iter()
                                .filter(|accessor| !accessor.private_name())
                                .map(|accessor| accessor.name().name.as_str()),
                        )
                        .collect(),
                )),
                _ => None,
            })
            .collect(),
        generic_rest,
        externals,
        shapes: typed_ast.shapes.iter().collect(),
        scopes: Vec::new(),
        in_scope: BTreeMap::new(),
        ahead: BTreeMap::new(),
        closures: 0,
        temporaries: BTreeMap::new(),
        held_temporaries: BTreeMap::new(),
        held_list_calls: Vec::new(),
        held_operands: BTreeMap::new(),
        proven_tags: Vec::new(),
        tested_steps: FxHashMap::default(),
        proven_classes: Vec::new(),
        proven_kinds: Vec::new(),
        chain_tests: BTreeSet::new(),
        kept_tests: BTreeMap::new(),
        present_chains: Vec::new(),
        declared_aliases: typed_ast
            .types
            .iter()
            .filter_map(|declaration| match declaration {
                TypedTypeDecl::Alias(alias) => Some((declared_name(modules, declaration), alias)),
                _ => None,
            })
            .collect(),
        narrow_bindings: BTreeSet::new(),
        updated: BTreeSet::new(),
        template_sites: BTreeSet::new(),
        seen_exprs: vec![false; typed_ast.exprs_len()],
        seen_stmts: vec![false; typed_ast.stmts_len()],
        loops: 0,
        switches: 0,
        exhaustive: BTreeSet::new(),
        in_function: false,
        seen_closures: BTreeSet::new(),
        assigned_closures: BTreeSet::new(),
        declared_placeholders: BTreeSet::new(),
        depth: 0,
        with_errors,
        body_of: None,
        prologue_bodies: BTreeSet::new(),
        prologue_statements: BTreeSet::new(),
        prologue_inputs: BTreeSet::new(),
        spread_sources: BTreeMap::new(),
        packed_view_parents: BTreeMap::new(),
        spread_values: BTreeSet::new(),
        spread_reads: BTreeSet::new(),
    };
    for global in &typed_ast.globals {
        validator.shaped(&global.ty, "a declaration's type has no shape")?;
        validator.type_parameters_in_scope(&global.ty)?;
    }
    for statement in &typed_ast.top_level_statements {
        validator.statement(*statement, None)?;
    }
    validator.held_lists_in_scope()?;
    for function in &typed_ast.functions {
        validator.type_parameters = function.generics.names.iter().map(String::as_str).collect();
        validator.type_parameter_bounds = bounds_of(&function.generics);
        validator.in_scope_types.clear();
        for ty in function
            .params
            .iter()
            .map(|param| &param.ty)
            .chain(std::iter::once(&function.return_type))
        {
            validator.shaped(ty, "a declaration's type has no shape")?;
            validator.type_parameters_in_scope(ty)?;
        }
        for bound in function.generics.constraints.values() {
            validator.type_parameters_in_scope(bound)?;
        }
        // A type guard returns a `boolean` and an assertion nothing, of
        // one of the function's parameters.
        if let Some(predicate) = &function.type_predicate {
            if !predicate_fits(predicate, function.params.len(), &function.return_type) {
                return Err(invalid(
                    "a function's type predicate does not fit its signature",
                ));
            }
            validator.type_parameters_in_scope(&predicate.asserted_type)?;
        }
        parameters(&function.params)?;
        validator.scopes.clear();
        validator.in_scope.clear();
        validator.ahead.clear();
        // (Each function's temporaries its own: a static member's copies
        // declare the names its own function does, I-424.)
        validator.temporaries.clear();
        validator.held_operands.clear();
        validator.scopes.push(Vec::new());
        for param in &function.params {
            validator.declare(&param.name.name)?;
        }
        validator.in_function = true;
        let body = typed_ast.try_stmt(function.body).map_err(arena)?;
        if !matches!(body.kind, TypedStmtKind::Block(_)) {
            return Err(invalid("a function's body is no block"));
        }
        // A defaulted parameter's function, or a pattern's (INT-057),
        // opens with the parameters' initializations.
        if function.params.iter().any(initializes_in_prologue)
            && !typed_ast
                .parameter_default_prologues
                .contains_key(&function.body)
        {
            return Err(invalid(
                "a defaulted or a pattern's parameter's function runs no prologue",
            ));
        }
        validator.body_of = Some(&function.params);
        validator.result_type = Some(&function.return_type);
        validator.statement(function.body, None)?;
        validator.held_lists_in_scope()?;
        validator.in_function = false;
        validator.type_parameters.clear();
        validator.type_parameter_bounds.clear();
        validator.in_scope_types.clear();
    }
    for declaration in &typed_ast.types {
        if let TypedTypeDecl::Class(class) = declaration {
            validator.class_declaration(class)?;
        }
    }
    declares_what_it_names(typed_ast, modules, with_errors)?;
    // The exhaustive discriminants are those of the `switch`es that have
    // no `default` and leave nothing unmatched (INT-055).
    if typed_ast.exhaustive_switches != validator.exhaustive {
        return Err(invalid(
            "the exhaustive switches are not those of no `default` that leave nothing unmatched",
        ));
    }
    validator.closure_tables()?;
    validator.prologue_tables()?;
    validator.spread_tables()?;
    validator.static_receiver_table()?;
    listed_undefineds_are_missing_values(typed_ast)?;
    // A call's authored arguments are kept under the call's span, by
    // which the back end finds them.
    let mut spans = BTreeSet::new();
    for (index, seen) in validator.seen_exprs.iter().enumerate() {
        if *seen
            && let Ok(index) = u32::try_from(index)
            && let Ok(expression) = typed_ast.try_expr(ExprId(index))
        {
            let span = expression.span;
            spans.insert((span.file.0, span.start, span.end));
        }
    }
    if typed_ast
        .authored_arguments
        .keys()
        .any(|span| !spans.contains(span))
    {
        return Err(invalid(
            "authored arguments are kept under the span of no expression of the tree",
        ));
    }
    // The type a postfix update reads its binding at is kept under the
    // updated name's span (INT-020).
    if typed_ast
        .postfix_operand_types
        .keys()
        .any(|span| !validator.updated.contains(span))
    {
        return Err(invalid(
            "a postfix update's operand type is kept under the span of no update of the tree",
        ));
    }
    let authored = typed_ast.authored_arguments.values().flatten();
    for argument in authored {
        let reached = usize::try_from(argument.expr_id().0)
            .ok()
            .and_then(|index| validator.seen_exprs.get(index));
        if reached != Some(&true) {
            return Err(invalid("an authored argument is no expression of the tree"));
        }
    }
    // A dispatched call's groups share the call's span, so the authored
    // list one group keeps is the others' too (INT-030): it holds only
    // reads of the call's held arguments (`#argument_<n>`), which every
    // group reads alike and which have no effect.
    for list in typed_ast.authored_arguments.values() {
        let mut held = 0usize;
        for argument in list {
            let expression = typed_ast.try_expr(argument.expr_id()).map_err(arena)?;
            if matches!(&expression.kind, TypedExprKind::LocalRef { ident, .. } if is_held_argument(&ident.name))
            {
                held = held.saturating_add(1);
            }
        }
        if held != 0 && held != list.len() {
            return Err(invalid(
                "a held call's authored arguments are not all reads of its held arguments",
            ));
        }
    }
    Ok(())
}

/// Whether `public` names a static of a class of `types`: it is the
/// class's mangled name, the static segment and a name
/// (`mangle::static_member`), at any of its static segments (a module's
/// path, a segment of its class's name, may be `static`).
fn names_static_of(public: &str, types: &BTreeSet<&str>) -> bool {
    const SEGMENT: &str = "#static#";
    public
        .match_indices(SEGMENT)
        .any(|(at, _)| public.get(..at).is_some_and(|class| types.contains(class)))
}

/// `Ok` where each read the tree widened (row `missing-value`,
/// `widened_missing_reads`) is typed as its written type with `undefined`
/// (the written type itself where it holds `undefined` already).
fn widened_reads_are_written_with_undefined(typed_ast: &TypedAst) -> Result<(), CompilerFailure> {
    for (id, written) in &typed_ast.widened_missing_reads {
        let expr = typed_ast
            .try_expr(*id)
            .map_err(|_| invalid("a widened read is no node of the tree"))?;
        let widened = if written.holds_undefined() {
            written.clone()
        } else {
            Type::union(vec![written.clone(), Type::Undefined])
        };
        if expr.ty != widened {
            return Err(invalid(
                "a widened read is not typed as its written type with `undefined`",
            ));
        }
    }
    Ok(())
}

/// `Ok` where each `undefined` listed as a read that found no value
/// (`widened_missing_reads`, CD-047) is the initializer of a chain's missing
/// value (`chains`' `missing_absent`).
fn listed_undefineds_are_missing_values(typed_ast: &TypedAst) -> Result<(), CompilerFailure> {
    let mut listed = BTreeSet::new();
    for id in typed_ast.widened_missing_reads.keys() {
        let expr = typed_ast.try_expr(*id).map_err(arena)?;
        if matches!(expr.kind, TypedExprKind::Undefined) {
            listed.insert(*id);
        }
    }
    if listed.is_empty() {
        return Ok(());
    }
    for id in typed_ast.stmt_ids().map_err(arena)? {
        if let TypedStmtKind::Const { name, value, .. } =
            &typed_ast.try_stmt(id).map_err(arena)?.kind
            && is_role(&name.name, super::chains::MISSING_TEMPORARY)
        {
            listed.remove(value);
        }
    }
    if listed.is_empty() {
        Ok(())
    } else {
        Err(invalid(
            "an `undefined` listed as a missing read is no chain's missing value",
        ))
    }
}

/// The globals of the private static fields (`static #s = 1`) the classes of
/// the tree declare, a static auto-accessor's storage among them.
fn private_statics(typed_ast: &TypedAst) -> BTreeSet<MangledName> {
    typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Class(class) => Some(class),
            _ => None,
        })
        .flat_map(|class| {
            class
                .static_fields
                .iter()
                .filter(|(_, field)| field.private_name)
                .map(|(name, _)| mangle::static_member(&class.mangled_name, name))
        })
        .collect()
}

/// Whether each entry of the tree's `exports` (`exports`) names what the
/// tree holds: a function's entry a function of the tree, a global's a
/// global, each under a public name of the tree's package (codegen exports
/// them by it, and fails on a target it lacks), a class's static's under
/// its own name of the class's module; a type's entry a
/// declaration of the tree, under its own mangled name (a type is never
/// rebranded: of a package's module, `mod:<package>#…`, INT-007).
fn exports_are_held(
    typed_ast: &TypedAst,
    modules: &ModuleSet,
    globals: &BTreeSet<&MangledName>,
    functions: &BTreeMap<&MangledName, Callee>,
) -> Result<(), CompilerFailure> {
    if typed_ast.exports.is_empty() {
        return Ok(());
    }
    let types: BTreeSet<MangledName> = typed_ast
        .types
        .iter()
        .map(|declaration| declared_name(modules, declaration))
        .collect();
    let type_names: BTreeSet<&str> = types.iter().map(MangledName::as_str).collect();
    let prefix = submilli_front_end::mangle::package_symbol(&typed_ast.package_name, "");
    // A function's and a global's entries share the module's export names.
    let mut public: BTreeSet<(bool, &MangledName)> = BTreeSet::new();
    for entry in &typed_ast.exports {
        if !public.insert((entry.kind == ExportKind::Type, &entry.public_name)) {
            return Err(invalid("two exports share a public name"));
        }
        // A value's public name is the package's, or, of a class's static
        // (`<class>#static#<name>`), its own name of the class's module,
        // or one the class lists of a static it inherits, whose target is
        // the static of the class that declares it (`inherited_statics`).
        let value_public = entry.public_name.as_str().starts_with(prefix.as_str())
            || (modules.is_own(entry.public_name.as_str())
                && (entry.public_name == entry.target
                    || names_static_of(entry.public_name.as_str(), &type_names)));
        let (held, public) = match entry.kind {
            ExportKind::Function => (functions.contains_key(&entry.target), value_public),
            ExportKind::Global => (globals.contains(&entry.target), value_public),
            ExportKind::Type => (
                types.contains(&entry.target) && entry.public_name == entry.target,
                modules.is_own(entry.public_name.as_str()),
            ),
        };
        if !held || !public {
            return Err(invalid(
                "an export's target is no declaration of the tree of its kind, or its public name no name of the tree's package",
            ));
        }
    }
    Ok(())
}

/// Whether no interface of the tree extends itself, through the tree's
/// interfaces its `extends` names (I-382: the back end's walk of the
/// bases would not end). Iterative, each interface visited once.
fn interfaces_extend_no_cycle(
    typed_ast: &TypedAst,
    modules: &ModuleSet,
) -> Result<(), CompilerFailure> {
    let bases: BTreeMap<MangledName, Vec<&MangledName>> = typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Interface(interface) => Some((
                declared_name(modules, declaration),
                interface
                    .extends
                    .iter()
                    .filter_map(|base| match base {
                        Type::InterfaceRef { mangled, .. } => Some(mangled),
                        _ => None,
                    })
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    // Of each interface: absent, on the walk's path (`false`), or done.
    let mut state: BTreeMap<&MangledName, bool> = BTreeMap::new();
    for start in bases.keys() {
        if state.contains_key(start) {
            continue;
        }
        state.insert(start, false);
        let mut path: Vec<(&MangledName, usize)> = vec![(start, 0)];
        while let Some((current, next)) = path.last_mut() {
            let base = bases.get(*current).and_then(|of| of.get(*next)).copied();
            *next = next.saturating_add(1);
            let Some(base) = base else {
                state.insert(*current, true);
                path.pop();
                continue;
            };
            let Some((base, _)) = bases.get_key_value(base) else {
                continue;
            };
            match state.get(base) {
                Some(false) => return Err(invalid("an interface extends itself")),
                Some(true) => {}
                None => {
                    state.insert(base, false);
                    path.push((base, 0));
                }
            }
        }
    }
    Ok(())
}

/// The mangled name of the type declaration `declaration` of the
/// lowering's modules: a class's own, any other's its name's in the module
/// its name is in (`module_set`: of a script, a key of the package, the
/// back end's `mangle::package_symbol`).
pub(super) fn declared_name(modules: &ModuleSet, declaration: &TypedTypeDecl) -> MangledName {
    let name = match declaration {
        TypedTypeDecl::Class(declaration) => return declaration.mangled_name.clone(),
        TypedTypeDecl::Interface(declaration) => &declaration.name,
        TypedTypeDecl::NumberEnum(declaration) => &declaration.name,
        TypedTypeDecl::StringEnum(declaration) => &declaration.name,
        TypedTypeDecl::Alias(declaration) => &declaration.name,
    };
    modules.top_symbol_in_file(name.span.file, &name.name)
}

/// The members of each enum `typed_ast` declares, by the enum's mangled
/// name, with their values.
fn declared_enums<'t>(
    typed_ast: &'t TypedAst,
    modules: &ModuleSet,
) -> BTreeMap<MangledName, BTreeMap<&'t str, EnumValue>> {
    typed_ast
        .types
        .iter()
        .filter_map(|declaration| {
            let (name, members): (&Ident, BTreeMap<&str, EnumValue>) = match declaration {
                TypedTypeDecl::NumberEnum(declaration) => (
                    &declaration.name,
                    declaration
                        .members
                        .iter()
                        .map(|member| {
                            (
                                member.name.name.as_str(),
                                EnumValue::Number(LiteralF64(member.value)),
                            )
                        })
                        .collect(),
                ),
                TypedTypeDecl::StringEnum(declaration) => (
                    &declaration.name,
                    declaration
                        .members
                        .iter()
                        .map(|member| {
                            (
                                member.name.name.as_str(),
                                EnumValue::String(member.value.clone()),
                            )
                        })
                        .collect(),
                ),
                TypedTypeDecl::Interface(_) | TypedTypeDecl::Class(_) | TypedTypeDecl::Alias(_) => {
                    return None;
                }
            };
            Some((
                modules.top_symbol_in_file(name.span.file, &name.name),
                members,
            ))
        })
        .collect()
}

/// Whether every named type of the tree's package that the tree's types
/// refer to (an interface, an alias, an enum) is a declaration of the
/// tree: the back end finds a script's alias among the tree's
/// declarations, and fails on one it lacks. The types read are the
/// expressions' and the type arguments and result casts of their generic
/// calls, the locals', the globals', the functions' signatures and
/// bounds, the runtime tests' and the declarations' own. Iterative: a type nests as deep as
/// its limits allow.
fn declares_what_it_names(
    typed_ast: &TypedAst,
    modules: &ModuleSet,
    with_errors: bool,
) -> Result<(), CompilerFailure> {
    // Each declaration by its mangled name, with its count of type
    // parameters (an enum here has none).
    let declared: BTreeMap<MangledName, usize> = typed_ast
        .types
        .iter()
        .map(|declaration| {
            let generics = match declaration {
                TypedTypeDecl::Interface(declaration) => declaration.generics.len(),
                TypedTypeDecl::Class(declaration) => declaration.generics.len(),
                TypedTypeDecl::NumberEnum(_) | TypedTypeDecl::StringEnum(_) => 0,
                TypedTypeDecl::Alias(declaration) => declaration.generics.len(),
            };
            (declared_name(modules, declaration), generics)
        })
        .collect();
    declarations_name_their_own_parameters(typed_ast)?;
    // Every type of the tree (a generic function type may be anywhere,
    // INT-038, INT-049).
    let mut pending: Vec<&Type> = Vec::new();
    for id in typed_ast.expr_ids().map_err(arena)? {
        let expression = typed_ast.try_expr(id).map_err(arena)?;
        pending.push(&expression.ty);
        match &expression.kind {
            TypedExprKind::GenericCall {
                type_args,
                return_cast,
                ..
            }
            | TypedExprKind::GenericMethodCall {
                type_args,
                return_cast,
                ..
            } => {
                pending.extend(type_args);
                pending.extend(return_cast);
            }
            TypedExprKind::CallClosure { type_args, .. }
            | TypedExprKind::InstantiateFunction { type_args, .. }
            | TypedExprKind::SuperMethodCall { type_args, .. } => pending.extend(type_args),
            TypedExprKind::InstanceOf { class, .. } => pending.push(class),
            TypedExprKind::Closure {
                generics,
                params,
                return_type,
                ..
            } => {
                pending.extend(generics.constraints.values());
                pending.extend(params.iter().map(|param| &param.ty));
                pending.push(return_type);
            }
            _ => {}
        }
    }
    for id in typed_ast.stmt_ids().map_err(arena)? {
        if let TypedStmtKind::Let { ty, .. } | TypedStmtKind::Const { ty, .. } =
            &typed_ast.try_stmt(id).map_err(arena)?.kind
        {
            pending.push(ty);
        }
    }
    pending.extend(typed_ast.globals.iter().map(|global| &global.ty));
    for function in &typed_ast.functions {
        pending.extend(function.params.iter().map(|param| &param.ty));
        pending.push(&function.return_type);
        pending.extend(function.generics.constraints.values());
    }
    for (key, test) in &typed_ast.runtime_type_tests {
        pending.push(key);
        match test {
            FieldNarrowingTest::Shape(shape) => pending.push(shape),
            FieldNarrowingTest::Interface(interface) => {
                pending.extend(interface.members.values().map(|member| &member.ty));
                pending.extend(&interface.call);
                for index in submilli_front_end::stored_index_signatures(
                    &interface.index,
                    &interface.more_indexes,
                ) {
                    pending.push(&index.key);
                    pending.push(&index.value);
                }
            }
            FieldNarrowingTest::NonNull
            | FieldNarrowingTest::Substituted
            | FieldNarrowingTest::Representation => {}
        }
    }
    for declaration in &typed_ast.types {
        match declaration {
            TypedTypeDecl::Alias(alias) => {
                pending.push(&alias.ty);
                pending.extend(alias.generics.constraints.values());
            }
            TypedTypeDecl::Interface(interface) => {
                pending.extend(interface.generics.constraints.values());
                pending.extend(&interface.extends);
                for index in submilli_front_end::stored_index_signatures(
                    &interface.index,
                    &interface.more_indexes,
                ) {
                    pending.push(&index.key);
                    pending.push(&index.value);
                }
                for member in &interface.members {
                    match member {
                        TypedInterfaceMember::Property { ty, .. } => pending.push(ty),
                        TypedInterfaceMember::Method {
                            generics,
                            params,
                            return_type,
                            ..
                        }
                        | TypedInterfaceMember::CallSignature {
                            generics,
                            params,
                            return_type,
                            ..
                        }
                        | TypedInterfaceMember::ConstructSignature {
                            generics,
                            params,
                            return_type,
                            ..
                        } => {
                            pending.extend(generics.constraints.values());
                            pending.extend(params.iter().map(|param| &param.ty));
                            pending.push(return_type);
                        }
                    }
                }
            }
            TypedTypeDecl::NumberEnum(_)
            | TypedTypeDecl::StringEnum(_)
            | TypedTypeDecl::Class(_) => {}
        }
    }
    let mut seen: BTreeSet<&Type> = BTreeSet::new();
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        if let Type::InterfaceRef {
            mangled,
            package: of,
            ..
        }
        | Type::ClassRef {
            mangled,
            package: of,
            ..
        }
        | Type::Alias {
            mangled,
            package: of,
            ..
        }
        | Type::AliasRef {
            mangled,
            package: of,
            ..
        }
        | Type::NumberEnum {
            mangled,
            package: of,
            ..
        }
        | Type::StringEnum {
            mangled,
            package: of,
            ..
        } = ty
            && of.0 == typed_ast.package_name
            // (A refused declaration is left out of the tree that comes beside
            // its error, and a type no error covers may name it: a default of
            // a method's type parameter.)
            && !(with_errors && !declared.contains_key(mangled))
        {
            let Some(generics) = declared.get(mangled) else {
                return Err(invalid(
                    "a type names a type of the tree's package it does not declare",
                ));
            };
            let passed = match ty {
                Type::InterfaceRef { args, .. }
                | Type::ClassRef { args, .. }
                | Type::Alias { args, .. }
                | Type::AliasRef { args, .. } => args.len(),
                _ => 0,
            };
            // (A type parameter declared twice, TypeScript's TS2300, is one of
            // the declaration's.)
            if passed != *generics && !with_errors {
                return Err(invalid(
                    "a type names a declaration of the tree with another count of type arguments than its type parameters",
                ));
            }
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
    Ok(())
}

/// Whether each declaration of the tree names no type parameter but its
/// own (and, in a method's signature, the method's).
fn declarations_name_their_own_parameters(typed_ast: &TypedAst) -> Result<(), CompilerFailure> {
    for declaration in &typed_ast.types {
        match declaration {
            TypedTypeDecl::Alias(alias) => {
                let own: BTreeSet<&str> = alias.generics.iter().map(String::as_str).collect();
                let mut types: Vec<&Type> = vec![&alias.ty];
                types.extend(alias.generics.constraints.values());
                names_only(types, &own)?;
            }
            TypedTypeDecl::Interface(interface) => {
                let own: BTreeSet<&str> = interface.generics.iter().map(String::as_str).collect();
                let mut types: Vec<&Type> = interface.generics.constraints.values().collect();
                types.extend(&interface.extends);
                for index in submilli_front_end::stored_index_signatures(
                    &interface.index,
                    &interface.more_indexes,
                ) {
                    types.push(&index.key);
                    types.push(&index.value);
                }
                for member in &interface.members {
                    match member {
                        TypedInterfaceMember::Property { ty, .. } => types.push(ty),
                        TypedInterfaceMember::Method {
                            generics,
                            params,
                            return_type,
                            ..
                        }
                        | TypedInterfaceMember::CallSignature {
                            generics,
                            params,
                            return_type,
                            ..
                        }
                        | TypedInterfaceMember::ConstructSignature {
                            generics,
                            params,
                            return_type,
                            ..
                        } => {
                            let mut with_own = own.clone();
                            with_own.extend(generics.iter().map(String::as_str));
                            let mut signature: Vec<&Type> = generics.constraints.values().collect();
                            signature.extend(params.iter().map(|param| &param.ty));
                            signature.push(return_type);
                            names_only(signature, &with_own)?;
                        }
                    }
                }
                names_only(types, &own)?;
            }
            TypedTypeDecl::Class(class) => class_names_its_own_parameters(class)?,
            TypedTypeDecl::NumberEnum(_) | TypedTypeDecl::StringEnum(_) => {}
        }
    }
    Ok(())
}

/// Whether the class `class` names no type parameter but its own in its
/// fields, constructor, accessors and base, and but its own and a
/// method's own in a method's signature, each of whose names is apart
/// from the class's (`generic_classes`: a type of the tree names one
/// parameter by one name). (Its static methods are functions of the
/// tree, of their own type parameters.)
fn class_names_its_own_parameters(class: &TypedClassDecl) -> Result<(), CompilerFailure> {
    let own: BTreeSet<&str> = class.generics.iter().map(String::as_str).collect();
    let mut types: Vec<&Type> = class.generics.constraints.values().collect();
    types.extend(class.fields.iter().map(|field| &field.ty));
    if let Some(constructor) = &class.constructor {
        types.extend(constructor.params.iter().map(|param| &param.ty));
    }
    types.extend(class.inherited_ctor_params.iter().map(|param| &param.ty));
    if let Some(extends) = &class.extends {
        types.extend(&extends.args);
    }
    for accessor in &class.accessors {
        match accessor {
            TypedClassAccessor::Getter { ret_ty, .. } => types.push(ret_ty),
            TypedClassAccessor::Setter { param, .. } => types.push(&param.ty),
        }
    }
    names_only(types, &own)?;
    for method in &class.methods {
        if method
            .generics
            .iter()
            .any(|name| own.contains(name.as_str()))
        {
            return Err(invalid("a method's type parameter is named as its class's"));
        }
        let mut with_own = own.clone();
        with_own.extend(method.generics.iter().map(String::as_str));
        let mut signature: Vec<&Type> = method.generics.constraints.values().collect();
        signature.extend(method.params.iter().map(|param| &param.ty));
        signature.push(&method.return_type);
        names_only(signature, &with_own)?;
    }
    Ok(())
}

/// Whether `ty`, a closure's type, is the function type of its signature:
/// the generic function type of its own type parameters `generics` by
/// position (a plain one where it has none), of its parameters' slots,
/// its result and a predicate that fits them.
fn closure_is_of_its_type(
    ty: &Type,
    generics: &GenericParameters,
    params: &[TypedParam],
    return_type: &Type,
) -> bool {
    let signature = Type::Function {
        generics: generics.clone(),
        params: params.iter().map(|param| param.ty.clone()).collect(),
        optional: omittable_count(params),
        ret: Box::new(return_type.clone()),
        predicate: None,
        has_rest: params.last().is_some_and(|param| param.rest),
    };
    let Type::Function {
        predicate,
        generics: own,
        ..
    } = ty
    else {
        return false;
    };
    if own.names.len() != generics.names.len() {
        return false;
    }
    let without_predicate = match ty.clone() {
        Type::Function {
            generics,
            params,
            optional,
            ret,
            has_rest,
            ..
        } => Type::Function {
            generics,
            params,
            optional,
            ret,
            predicate: None,
            has_rest,
        },
        other => other,
    };
    super::held_generics::with_canonical_binders(&without_predicate)
        == super::held_generics::with_canonical_binders(&signature)
        && predicate
            .as_deref()
            .is_none_or(|predicate| predicate_fits(predicate, params.len(), return_type))
}

/// Whether `types` name no type parameter but those of `allowed`.
/// Iterative: a type nests as deep as its limits allow.
fn names_only(types: Vec<&Type>, allowed: &BTreeSet<&str>) -> Result<(), CompilerFailure> {
    for ty in types {
        let mut binders = Binders::default();
        let mut pending = vec![(ty, 0)];
        while let Some((ty, scope)) = pending.pop() {
            if let Type::TypeVar(name) = ty
                && !allowed.contains(name.as_str())
                && !binders.binds(scope, name)
            {
                return Err(invalid(
                    "a declaration names a type parameter that is not its own",
                ));
            }
            binders.push_children(ty, scope, &mut pending);
        }
    }
    Ok(())
}

/// The type variables bound inside a type being walked: a mapped type's key
/// in its bound, `as` clause and template, a conditional type's `infer` names in
/// its `extends` type and true branch (CD-004). Each scope is its parent
/// and the names one type binds, and a walk carries the scope of each type
/// it has yet to visit; scope `0` binds none.
#[derive(Default)]
pub(crate) struct Binders<'t> {
    /// Each scope past `0`: its parent and the names it binds, a set so
    /// that a lookup costs one read per scope around it (as deep as the
    /// type, which its limits bound).
    scopes: Vec<(usize, rustc_hash::FxHashSet<&'t str>)>,
}

impl<'t> Binders<'t> {
    /// Whether `scope` (or a scope around it) binds `name`. A chain of
    /// scopes is as deep as the type, which its limits bound.
    pub(crate) fn binds(&self, mut scope: usize, name: &str) -> bool {
        while let Some((parent, names)) = scope.checked_sub(1).and_then(|at| self.scopes.get(at)) {
            if names.contains(name) {
                return true;
            }
            scope = *parent;
        }
        false
    }

    /// The scope inside `scope` that binds `names` as well.
    fn enter(&mut self, scope: usize, names: &'t [String]) -> usize {
        self.scopes
            .push((scope, names.iter().map(String::as_str).collect()));
        self.scopes.len()
    }

    /// Pushes the children of `ty`, which is in `scope`, each with the
    /// scope it is in.
    pub(crate) fn push_children(
        &mut self,
        ty: &'t Type,
        scope: usize,
        pending: &mut Vec<(&'t Type, usize)>,
    ) {
        match ty {
            Type::Mapped {
                key,
                constraint,
                name,
                template,
                ..
            } => {
                // (The key's bound may name the key: `[K in keyof K]`.)
                let inner = self.enter(scope, std::slice::from_ref(key));
                pending.push((constraint, inner));
                if let Some(name) = name {
                    pending.push((name, inner));
                }
                pending.push((template, inner));
            }
            Type::Conditional {
                check,
                extends,
                infers,
                infer_constraints,
                true_ty,
                false_ty,
            } => {
                pending.push((check, scope));
                pending.push((false_ty, scope));
                let inner = self.enter(scope, infers);
                pending.push((extends, inner));
                pending.push((true_ty, inner));
                // A constraint may name the clause's own `infer` names.
                for constraint in infer_constraints.iter().flatten() {
                    pending.push((constraint, inner));
                }
            }
            // A generic function type binds its own type parameters in its
            // bounds, parameters, result and predicate (INT-038).
            Type::Function { generics, .. } if !generics.is_empty() => {
                let inner = self.enter(scope, &generics.names);
                submilli_front_end::type_size::for_each_child(ty, |child| {
                    pending.push((child, inner));
                });
            }
            _ => submilli_front_end::type_size::for_each_child(ty, |child| {
                pending.push((child, scope));
            }),
        }
    }
}

struct Validator<'t> {
    /// The program whose work the walk is charged to.
    ast: &'t Ast,
    typed_ast: &'t TypedAst,
    /// The members of each enum the tree declares, by its mangled name.
    enums: BTreeMap<MangledName, BTreeMap<&'t str, EnumValue>>,
    /// The type parameters in scope: the function's whose body is walked
    /// (none at the top level), and the types already found to name no
    /// other.
    type_parameters: BTreeSet<&'t str>,
    /// The bounds of the type parameters in scope that have one, by name:
    /// the classes a held receiver of a type parameter's value may be an
    /// instance of are its bound's ([`Self::proves_class`], I-443).
    type_parameter_bounds: BTreeMap<&'t str, &'t Type>,
    in_scope_types: BTreeSet<&'t Type>,
    globals: BTreeSet<&'t MangledName>,
    functions: BTreeMap<&'t MangledName, Callee>,
    /// The parameters of each function of the tree, by its mangled name.
    function_params: BTreeMap<&'t MangledName, &'t [TypedParam]>,
    /// The result's type of the function or closure whose body is walked.
    result_type: Option<&'t Type>,
    /// The instance type of the class whose member's body or field
    /// initializer the walk is in (`classes`, INT-024): the type of its
    /// `this`.
    this_class: Option<Type>,
    /// The declaration of that class (`inheritance`, INT-063): what a
    /// `super` in the member names.
    this_declaration: Option<&'t TypedClassDecl>,
    /// Whether the walk is in that class's constructor's body (but a
    /// closure's in it), where `super(…)` is.
    in_constructor: bool,
    /// Each class the tree declares, by its mangled name, with the names
    /// of its instance's properties (fields and accessors).
    class_properties: BTreeMap<&'t MangledName, BTreeSet<&'t str>>,
    /// Each class the tree declares, by its mangled name.
    class_declarations: BTreeMap<&'t MangledName, &'t TypedClassDecl>,
    /// The globals of the private static fields the tree's classes declare.
    private_statics: BTreeSet<MangledName>,
    /// The private names (CD-028) each class of the tree declares: its
    /// mangled name, the name, and whether it is a method's (else a
    /// field's or an accessor's).
    private_members: BTreeSet<(&'t MangledName, &'t str, bool)>,
    /// The class each class of the tree extends, by their mangled names.
    class_parents: BTreeMap<&'t MangledName, &'t MangledName>,
    /// The rest parameters' slots of every function of the tree that has
    /// one: a generic call of it packs its declared elements.
    generic_rest: BTreeMap<&'t MangledName, &'t Type>,
    externals: &'t Externals,
    shapes: BTreeSet<&'t Shape>,
    /// The locals each enclosing block declared, innermost last.
    scopes: Vec<Vec<String>>,
    /// How many of the enclosing blocks declare each name.
    in_scope: BTreeMap<String, u32>,
    /// For each name a `Let` or a `Const` of an enclosing block declares,
    /// how many closures the walk was in at each such block, innermost
    /// last: a closure there may use it before its declaration, whose
    /// scope is its whole block (CD-014, INT-040).
    ahead: BTreeMap<&'t str, Vec<u32>>,
    /// How many closures the walk is in.
    closures: u32,
    /// The bindings of the narrowed reads met.
    narrow_bindings: BTreeSet<&'t str>,
    /// The type each dispatch's temporary is declared at (`held_values`;
    /// a temporary's name is the script's alone): its reads are at it.
    temporaries: BTreeMap<&'t str, &'t Type>,
    /// The written type of each temporary that holds a read that may
    /// find no value (row `missing-value`: an assignment's held value),
    /// stored as `T | undefined`: a read of it at `T` is tested by the
    /// back end, as a holding local's is.
    held_temporaries: BTreeMap<&'t str, Type>,
    /// The calls of the function being walked under whose span a held
    /// call's authored list is kept ([`Self::held_list_in_scope`]),
    /// checked once the function's temporaries are all declared.
    held_list_calls: Vec<ExprId>,
    /// The value each held operand of a property's or an element's write
    /// holds (`member_writes`' `#object_n` and `#property_n`), and each
    /// optional chain's held value (`chains`' `#chain_n`): a path read
    /// through one is read through its value.
    held_operands: BTreeMap<&'t str, ExprId>,
    /// What the enclosing branches of dispatches proved of their held
    /// receivers' `typeof` tags, innermost last: that it is the tag (a
    /// test's `then`), or that it is not (its `else`). A view in a branch
    /// is of the values its tests admit.
    proven_tags: Vec<(&'t str, TypeofTagKind, bool)>,
    /// What the steps of each cast by members (`member_casts`) test of its
    /// value, by the temporary that holds it.
    tested_steps: FxHashMap<&'t str, super::member_casts::TestedSteps<'t>>,
    /// What the enclosing branches of dispatches and writes by class
    /// proved of their held receivers' classes (`dispatch`'s
    /// `Reading::Class`, `class_writes`, INT-065), innermost last: that it
    /// is an instance of the class (an `instanceof` test's `then`), or
    /// that it is not (its `else`). A view of the held receiver as a
    /// class's instance is of the values those tests admit.
    proven_classes: Vec<(&'t str, &'t MangledName, bool)>,
    /// What the enclosing branches of dispatches and writes by an object's
    /// kind proved of their held receivers (`Array.isArray`, `instanceof
    /// Uint8Array`, INT-120), innermost last: that it is one (a test's
    /// `then`), or that it is not (its `else`). A view of the held receiver
    /// is of the values those tests admit.
    proven_kinds: Vec<(&'t str, ObjectKind, bool)>,
    /// The `Ternary`s of the held forms of optional chains (`chains`,
    /// INT-062) whose `Sequence` was walked and their `Ternary` not yet.
    chain_tests: BTreeSet<ExprId>,
    /// The `Ternary`s of the held forms that keep their value where it is
    /// absent (`chains`' `lower_held_present`, I-414) whose `Sequence` was
    /// walked and the `Ternary` not yet, each with whether its `else` is
    /// where the held value is present (the last test's).
    kept_tests: BTreeMap<ExprId, bool>,
    /// The held values of optional chains whose test proved them present,
    /// innermost last: the rest of a chain reads them viewed so.
    present_chains: Vec<&'t str>,
    /// The type aliases the tree declares, by their mangled names.
    declared_aliases: BTreeMap<MangledName, &'t TypedTypeAliasDecl>,
    /// The spans of the names the postfix updates the walk reached update
    /// (INT-020), which key `postfix_operand_types`.
    updated: BTreeSet<(u32, u32, u32)>,
    /// The spans of the template objects the walk reached: one node a
    /// tagged template's site (CD-016, `templates`), as the back end makes
    /// one object a node.
    template_sites: BTreeSet<(u32, u32, u32)>,
    /// The nodes the walk reached.
    seen_exprs: Vec<bool>,
    seen_stmts: Vec<bool>,
    /// The loops around the statement, of its function or closure.
    loops: u32,
    /// The `switch`es around the statement, of its function or closure: a
    /// `break` ends one (INT-055).
    switches: u32,
    /// The discriminants of the `switch`es the walk reached that have no
    /// `default` and leave nothing unmatched (`exhaustive_switches`).
    exhaustive: BTreeSet<ExprId>,
    in_function: bool,
    /// The closures the walk reached, those an assignment gives the
    /// local of their nested function's name, and the placeholders a
    /// `let` declares.
    seen_closures: BTreeSet<ExprId>,
    assigned_closures: BTreeSet<ExprId>,
    declared_placeholders: BTreeSet<ExprId>,
    /// The recursion of the walk; the lowering bounds the tree's height.
    depth: u32,
    /// Whether the tree comes with errors, so that a placeholder may be in
    /// it (INT-026).
    with_errors: bool,
    /// The parameters of the function or closure whose body block the
    /// walk is about to enter, which may open with their initializations
    /// (`parameters`, INT-037).
    body_of: Option<&'t [TypedParam]>,
    /// The bodies, the initializations and the reads of arguments of the
    /// parameter prologues the walk reached.
    prologue_bodies: BTreeSet<StmtId>,
    prologue_statements: BTreeSet<StmtId>,
    prologue_inputs: BTreeSet<ExprId>,
    /// The array of each call's arguments bound by position (`spreads`,
    /// `tuple_call_spread_sources`), by the call that reads it, once
    /// walked: its reads share it, the call's alone.
    spread_sources: BTreeMap<ExprId, ExprId>,
    /// Each view of a call's packed rest arguments walked so far
    /// (`packed_views`), by the expression it is in (its call).
    packed_view_parents: BTreeMap<ExprId, Option<ExprId>>,
    /// The sources spread into a rest parameter's array walked so far
    /// (`call_spread_values`), and the reads of an array of a call's
    /// arguments (`call_spread_index_reads`).
    spread_values: BTreeSet<ExprId>,
    spread_reads: BTreeSet<ExprId>,
}

impl<'t> Validator<'t> {
    fn enter(&mut self) -> Result<(), CompilerFailure> {
        // The lowering stops at `MAX_TYPED_HEIGHT` levels, one a node; twice
        // that is slack.
        if self.depth > MAX_TYPED_HEIGHT.saturating_mul(2) {
            return Err(invalid("the tree is taller than the lowering allows"));
        }
        self.depth = self.depth.saturating_add(1);
        if self.ast.out_of_work() {
            return Err(failure_of_budget(self.ast));
        }
        Ok(())
    }

    /// The statement `id`, the child of a statement `parent` (`None` for a
    /// root).
    fn statement(&mut self, id: StmtId, parent: Option<StmtId>) -> Result<(), CompilerFailure> {
        if parent.is_some_and(|parent| id.0 >= parent.0) {
            return Err(invalid("a statement does not come before its parent"));
        }
        self.enter()?;
        let statement = self.typed_ast.try_stmt(id).map_err(arena)?;
        once(&mut self.seen_stmts, id.0)?;
        // Only a function's or a closure's body block opens with its
        // parameters' initializations.
        let body_of = self.body_of.take();
        match &statement.kind {
            TypedStmtKind::Block(statements) => {
                let prologue = match self.typed_ast.parameter_default_prologues.get(&id) {
                    Some(count) => {
                        let Some(params) = body_of else {
                            return Err(invalid("a parameter prologue opens no function's body"));
                        };
                        self.prologue_bodies.insert(id);
                        Some((params, *count))
                    }
                    None => None,
                };
                // (A parameter prologue's statements are initializations,
                // `prologue_block`; a pattern's `let`s and `const`s among
                // them declare locals of the block, declared ahead with
                // its others.)
                let ahead = self.declare_ahead(statements)?;
                self.scopes.push(Vec::new());
                let walked = match prologue {
                    Some((params, count)) => self.prologue_block(id, statements, params, count),
                    None => statements
                        .iter()
                        .try_for_each(|child| self.statement(*child, Some(id))),
                };
                self.leave_scope();
                self.leave_ahead(&ahead);
                walked?;
            }
            TypedStmtKind::Let {
                name, ty, value, ..
            }
            | TypedStmtKind::Const {
                name, ty, value, ..
            } => {
                // A local of a function, a closure or a block at the top
                // level (a local of the top level's frame).
                // (A function's and a closure's body has a scope.)
                if self.scopes.is_empty() {
                    return Err(invalid("a local declaration outside a function"));
                }
                self.shaped(ty, "a declaration's type has no shape")?;
                self.type_parameters_in_scope(ty)?;
                self.converted_into(ty, [*value])?;
                // A nested function's binding (INT-021): a `let` of a
                // placeholder closure.
                let declares_placeholder = matches!(statement.kind, TypedStmtKind::Let { .. })
                    && self.declares_placeholder(*value)?;
                self.expression(*value, None)?;
                if declares_placeholder {
                    self.declared_placeholders.insert(*value);
                }
                self.declare(&name.name)?;
            }
            TypedStmtKind::Expr(value) => self.expression(*value, None)?,
            // `throw` (`exceptions`, INT-056) of a value of any type, and
            // the `throw new TypeError(…)` of a method read off a value
            // (`function_values`, INT-052) in its closure's body.
            TypedStmtKind::Throw { value } => self.expression(*value, None)?,
            // `try` (`exceptions`): its block, its catch clause, whose
            // variable is bound in a scope around the clause's block, and
            // its `finally`.
            TypedStmtKind::Try {
                body,
                catches,
                finally,
            } => {
                self.try_block(*body, id)?;
                // Several clauses are `submilli` mode's (row
                // `typed-multi-catch`), each a scope of its own.
                for clause in catches {
                    self.shaped(&clause.ty, "a catch variable's type has no shape")?;
                    self.type_parameters_in_scope(&clause.ty)?;
                    self.scopes.push(Vec::new());
                    let walked = self
                        .declare(&clause.binding.name)
                        .and_then(|()| self.try_block(clause.body, id));
                    self.leave_scope();
                    walked?;
                }
                if let Some(finally) = finally {
                    self.try_block(*finally, id)?;
                }
            }
            TypedStmtKind::If {
                condition,
                then_block,
                else_block,
            } => {
                self.expression(*condition, None)?;
                // A write by class whose blocks a pattern's walk reaches as
                // statements (`class_writes`, `assignment_patterns`): its
                // `then` holds the tested class's instances, its `else` the
                // others (the held receiver is a `const`).
                // So does a write by the kind of its values (`keyed`'s
                // `write_by_element`): its `then` holds the tested kind's.
                let tested = self.held_class_test(*condition)?;
                let kind_tested = match tested {
                    Some(_) => None,
                    None => self.held_kind_test(*condition)?,
                };
                self.push_proven(tested, kind_tested, true);
                let then_valid = self.statement(*then_block, Some(id));
                self.pop_proven(tested, kind_tested);
                then_valid?;
                if let Some(otherwise) = else_block {
                    self.push_proven(tested, kind_tested, false);
                    let else_valid = self.statement(*otherwise, Some(id));
                    self.pop_proven(tested, kind_tested);
                    else_valid?;
                }
            }
            TypedStmtKind::While { condition, body } => {
                self.expression(*condition, None)?;
                self.loop_body(*body, id)?;
            }
            TypedStmtKind::DoWhile { body, condition } => {
                self.loop_body(*body, id)?;
                self.expression(*condition, None)?;
            }
            // A `for` is a scope of its own, of the locals of its head
            // (`loops`, INT-022).
            TypedStmtKind::For {
                init,
                condition,
                update,
                body,
            } => {
                // (A closure of one declarator may read a later one, as a
                // block's closures read its later locals, CD-014.)
                let ahead = self.declare_ahead(init)?;
                self.scopes.push(Vec::new());
                let walked = self.for_parts(id, init, *condition, *update, *body);
                self.leave_scope();
                self.leave_ahead(&ahead);
                walked?;
            }
            TypedStmtKind::ForOf {
                name,
                element_ty,
                iter,
                body,
                kind,
                ..
            } => {
                self.expression_at(*iter, None, Place::Iterated)?;
                let iterated = &self.typed_ast.try_expr(*iter).map_err(arena)?.ty;
                if super::loops::for_of_kind(iterated) != *kind {
                    return Err(invalid("a `for…of` iterates its value by another kind"));
                }
                // (A generic value is iterated through its bound's view, a
                // `Cast` to the refinement, or, where the contract keeps
                // its bound in the erased slot too, by its own iterator,
                // INT-072, D-455: the kind `for_of_kind` gives a value of
                // the erased slot, `Iterable`, which the test above holds.)
                self.shaped(element_ty, "a loop variable's type has no shape")?;
                self.type_parameters_in_scope(element_ty)?;
                // The loop variable is bound in a scope around the body.
                self.scopes.push(Vec::new());
                let walked = self
                    .declare(&name.name)
                    .and_then(|()| self.loop_body(*body, id));
                self.leave_scope();
                walked?;
            }
            TypedStmtKind::Break => {
                if self.loops == 0 && self.switches == 0 {
                    return Err(invalid("`break` outside a loop or a `switch`"));
                }
            }
            TypedStmtKind::Continue => {
                if self.loops == 0 {
                    return Err(invalid("`continue` outside a loop"));
                }
            }
            // `switch` (`switches`, INT-055).
            TypedStmtKind::Switch {
                discriminant,
                discriminant_ty,
                cases,
                default,
                unmatched,
            } => self.switch(
                id,
                *discriminant,
                discriminant_ty,
                cases,
                *default,
                unmatched.as_ref(),
            )?,
            TypedStmtKind::Return(value) => {
                if !self.in_function {
                    return Err(invalid("`return` outside a function"));
                }
                if let Some(value) = value {
                    if let Some(result) = self.result_type {
                        self.converted_into(result, [*value])?;
                    }
                    self.expression(*value, None)?;
                }
            }
            TypedStmtKind::AssignLocal {
                ident,
                value,
                target_ty,
                ..
            } => {
                self.converted_into(target_ty, [*value])?;
                self.local(&ident.name)?;
                self.expression(*value, None)?;
                // A nested function's closure is assigned to the local
                // of its name.
                if let Some(name) = self.typed_ast.nested_function_names.get(value) {
                    if name.name != ident.name {
                        return Err(invalid(
                            "a nested function's closure is assigned to another name",
                        ));
                    }
                    self.assigned_closures.insert(*value);
                }
            }
            TypedStmtKind::AssignGlobal { mangled, value, .. } => {
                self.global(mangled)?;
                self.expression(*value, None)?;
            }
            TypedStmtKind::AssignField { .. }
            | TypedStmtKind::AssignIndex { .. }
            | TypedStmtKind::SuperSet { .. } => {
                self.store(&statement.kind)?;
            }
            _ => {
                return Err(invalid(
                    "a statement of a kind the lowering does not produce",
                ));
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// The store `kind` (an `AssignField` or an `AssignIndex`): a field
    /// its receiver's type declares or one written by name, an element of
    /// the kind its receiver reads.
    fn store(&mut self, kind: &'t TypedStmtKind) -> Result<(), CompilerFailure> {
        match kind {
            TypedStmtKind::AssignField {
                receiver,
                name,
                value,
                private_name: Some(owner),
            } => {
                self.private_access(*receiver, owner, &name.name, false)?;
                self.expression_at(*receiver, None, Place::Receiver)?;
                self.expression(*value, None)
            }
            TypedStmtKind::AssignField {
                receiver,
                name,
                value,
                private_name: None,
            } => {
                let receiver_ty = self
                    .typed_ast
                    .try_expr(*receiver)
                    .map_err(arena)?
                    .ty
                    .clone();
                // (Kept with the field's name where it is looked up.)
                self.ast.count_steps(bytes_of(&receiver_ty));
                // A property of a class of the tree is one the class
                // declares (`classes`); any other receiver's is admitted
                // by name where the lowering wrote it so.
                let tree_class = match receiver_ty.peel() {
                    Type::ClassRef { mangled, .. }
                        if self.class_properties.contains_key(mangled) =>
                    {
                        Some(mangled)
                    }
                    _ => None,
                };
                // An own property over the prototype's member written on
                // an instance of a class of the tree (CD-022 (2)): a method
                // its class or a class it extends declares, or a member of
                // every object the lowering noted.
                let own = tree_class.is_some_and(|class| {
                    self.class_declares_method(class, &name.name)
                        || self
                            .externals
                            .own_properties
                            .contains(&(class.clone(), name.name.clone()))
                });
                if !own
                    && (tree_class.is_some()
                        || !self
                            .externals
                            .written
                            .contains(&(receiver_ty.clone(), name.name.clone())))
                {
                    self.field_of(*receiver, &name.name)?;
                }
                self.expression_at(*receiver, None, Place::Receiver)?;
                self.expression(*value, None)
            }
            TypedStmtKind::AssignIndex {
                receiver,
                index,
                value,
                elem_ty,
            } => {
                self.indexed(*receiver, *index, elem_ty)?;
                self.expression_at(*receiver, None, Place::Receiver)?;
                self.expression_at(*index, None, Place::ElementIndex)?;
                self.expression(*value, None)
            }
            // A base's accessor's property written through `super`
            // (`inheritance`, CD-021).
            TypedStmtKind::SuperSet { owner, name, value } => {
                self.super_accessor(owner, &name.name, false)?;
                self.expression(*value, None)
            }
            _ => Err(invalid("a store that is no field's or element's")),
        }
    }

    /// The accessor `name` of the class `owner` that a `SuperGet`
    /// (`getter`) or a `SuperSet` calls in a member of the class whose
    /// body the walk is in: `owner` is a class of the tree that the class
    /// extends, the nearest of its chain whose prototype has the property
    /// (no class between declares a method or an accessor of the name),
    /// and declares the half called (`inheritance`'s `super_accessor`).
    fn super_accessor(
        &self,
        owner: &MangledName,
        name: &str,
        getter: bool,
    ) -> Result<(), CompilerFailure> {
        let Some(class) = self.this_declaration else {
            return Err(invalid(
                "a `super` accessor's call outside a class's member",
            ));
        };
        if !self.is_ancestor(&class.mangled_name, owner) {
            return Err(invalid("a `super` accessor's call of no base of its class"));
        }
        let half = match self.class_declarations.get(owner) {
            // (An abstract half defines nothing a `super` access calls,
            // CD-030.)
            Some(declaration) => declaration.accessors.iter().any(|accessor| {
                !accessor.abstract_member()
                    && match accessor {
                        TypedClassAccessor::Getter { name: half, .. } => {
                            getter && half.name == name
                        }
                        TypedClassAccessor::Setter { name: half, .. } => {
                            !getter && half.name == name
                        }
                    }
            }),
            // A class not of the tree (a dependency's, or one of the
            // global scope a class of the tree extends, `Map`'s `size`,
            // INT-071): a half its declaration has, which the lowering
            // read (`super_accessors`).
            None => {
                self.externals
                    .super_accessors
                    .contains(&(owner.clone(), name.to_string(), getter))
            }
        };
        if !half {
            return Err(invalid(
                "a `super` accessor's call of a half its class does not declare",
            ));
        }
        // No class between declares the name on its prototype.
        let mut next = self.parent_of(&class.mangled_name);
        let mut steps = 0usize;
        while let Some(current) = next {
            if current == owner || steps > self.chain_bound() {
                break;
            }
            steps = steps.saturating_add(1);
            if let Some(between) = self.class_declarations.get(current)
                && (between
                    .methods
                    .iter()
                    .any(|method| method.name.name == name)
                    || between
                        .accessors
                        .iter()
                        .any(|accessor| accessor.name().name == name))
            {
                return Err(invalid(
                    "a `super` accessor's call past a nearer class that declares the name",
                ));
            }
            next = self.parent_of(current);
        }
        Ok(())
    }

    /// The write of the held value `assigned` that follows its declaration
    /// in a sequence (INT-020, INT-034), `kind`: the store of a read of it
    /// to a local, a global, a field or an element; or, after the key held
    /// by its name (`held_key`), the chain of the tests of the key's name
    /// whose blocks each store it once (`keyed`'s `write_by_key_name`,
    /// I-181). A loop down the chain.
    fn write_of_held(
        &mut self,
        kind: &'t TypedStmtKind,
        assigned: &str,
        held_key: Option<&str>,
    ) -> Result<(), CompilerFailure> {
        let mut kind = kind;
        loop {
            let value = match kind {
                TypedStmtKind::AssignLocal { value, .. }
                | TypedStmtKind::AssignGlobal { value, .. }
                | TypedStmtKind::AssignField { value, .. }
                | TypedStmtKind::AssignIndex { value, .. }
                | TypedStmtKind::SuperSet { value, .. } => *value,
                // A static accessor's setter called (`classes`).
                TypedStmtKind::Expr(call) => match self.static_setter_call(*call)? {
                    Some(value) => value,
                    None => return Err(invalid("an assignment used as a value writes nothing")),
                },
                // A write JavaScript rejects at run time, after its value is
                // held (`classes`' `StaticWritten::Throws`, I-352): a block of
                // one `throw` in the write's place.
                TypedStmtKind::Block(stmts) => {
                    let [throw] = stmts.as_slice() else {
                        return Err(invalid("an assignment used as a value writes nothing"));
                    };
                    if !matches!(
                        self.typed_ast.try_stmt(*throw).map_err(arena)?.kind,
                        TypedStmtKind::Throw { .. }
                    ) {
                        return Err(invalid("an assignment used as a value writes nothing"));
                    }
                    return self.statement(*throw, None);
                }
                TypedStmtKind::If {
                    condition,
                    then_block,
                    else_block: Some(else_block),
                } if held_key.is_some_and(|key| self.tests_key_name(*condition, key)) => {
                    self.expression(*condition, None)?;
                    let then_store = self.one_in_block(*then_block)?;
                    self.write_of_held(then_store, assigned, None)?;
                    kind = self.one_in_block(*else_block)?;
                    continue;
                }
                // A write the held receiver's class decides (`class_writes`,
                // INT-065): its `then` writes the instances of the tested
                // class, its `else` the others.
                TypedStmtKind::If {
                    condition,
                    then_block,
                    else_block: Some(else_block),
                } if let Some((held, class)) = self.held_class_test(*condition)? => {
                    self.expression(*condition, None)?;
                    let then_store = self.one_in_block(*then_block)?;
                    self.proven_classes.push((held, class, true));
                    let then_valid = self.write_of_held(then_store, assigned, held_key);
                    self.proven_classes.pop();
                    then_valid?;
                    let else_store = self.one_in_block(*else_block)?;
                    self.proven_classes.push((held, class, false));
                    let else_valid = self.write_of_held(else_store, assigned, held_key);
                    self.proven_classes.pop();
                    return else_valid;
                }
                // A write of an element whose values of a tag the held
                // receiver's `typeof` tests write nothing but throw (`keyed`'s
                // `write_by_element`: a string's element, INT-120): its
                // `then` throws, its `else` writes the others.
                TypedStmtKind::If {
                    condition,
                    then_block,
                    else_block: Some(else_block),
                } if let Some((held, tag @ TypeofTagKind::String)) =
                    self.held_tag_test(*condition)? =>
                {
                    self.expression(*condition, None)?;
                    let then_store = self.one_in_block(*then_block)?;
                    if !matches!(then_store, TypedStmtKind::Block(_)) {
                        return Err(invalid("a write of a tested tag that does not throw"));
                    }
                    // (Each block under what the test proved of the held
                    // receiver, as a dispatch's `Ternary`.)
                    self.proven_tags.push((held, tag, true));
                    let then_valid = self.write_of_held(then_store, assigned, None);
                    self.proven_tags.pop();
                    then_valid?;
                    let else_store = self.one_in_block(*else_block)?;
                    self.proven_tags.push((held, tag, false));
                    let else_valid = self.write_of_held(else_store, assigned, held_key);
                    self.proven_tags.pop();
                    return else_valid;
                }
                // A write the kind of the held receiver's value decides
                // (`keyed`'s `write_by_element`, INT-120): its `then` writes
                // the values of the tested kind, its `else` the others.
                TypedStmtKind::If {
                    condition,
                    then_block,
                    else_block: Some(else_block),
                } if let Some((held, tested)) = self.held_kind_test(*condition)? => {
                    self.expression(*condition, None)?;
                    let then_store = self.one_in_block(*then_block)?;
                    self.proven_kinds.push((held, tested, true));
                    let then_valid = self.write_of_held(then_store, assigned, held_key);
                    self.proven_kinds.pop();
                    then_valid?;
                    let else_store = self.one_in_block(*else_block)?;
                    self.proven_kinds.push((held, tested, false));
                    let else_valid = self.write_of_held(else_store, assigned, held_key);
                    self.proven_kinds.pop();
                    return else_valid;
                }
                _ => return Err(invalid("an assignment used as a value writes nothing")),
            };
            let mut read = self.typed_ast.try_expr(value).map_err(arena)?;
            // A byte array's store of a value converted to a number
            // (`keyed`'s `element_group_write`, INT-120): the conversion of
            // the read, where the store's receiver is a byte array (its
            // view, which the walk of the receiver holds to what the
            // branch proved: an `instanceof Uint8Array` test, or the tags
            // the tests before it leave, `string | Uint8Array`).
            if let TypedStmtKind::AssignIndex {
                receiver,
                elem_ty: Type::Number,
                ..
            } = kind
                && let TypedExprKind::Unary {
                    op: submilli_front_end::UnOp::Pos,
                    operand,
                } = &read.kind
                && matches!(
                    self.typed_ast.try_expr(*receiver).map_err(arena)?.ty.peel(),
                    Type::Uint8Array
                )
            {
                read = self.typed_ast.try_expr(*operand).map_err(arena)?;
            }
            if !matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == assigned)
            {
                return Err(invalid(
                    "an assignment used as a value writes no read of its temporary",
                ));
            }
            return match kind {
                // (What a held write writes is converted into its target as
                // any value it is assigned, INT-038, INT-048.)
                TypedStmtKind::AssignLocal {
                    ident, target_ty, ..
                } => {
                    self.converted_into(target_ty, [value])?;
                    self.local(&ident.name)?;
                    self.expression(value, None)
                }
                TypedStmtKind::AssignGlobal { mangled, .. } => {
                    self.global(mangled)?;
                    self.expression(value, None)
                }
                TypedStmtKind::Expr(call) => self.expression(*call, None),
                store => self.store(store),
            };
        }
    }

    /// The argument of the call `call`, where it is the call of a static
    /// accessor's setter of the tree (a function of one argument named as
    /// one, `static_names::is_setter`), or of one of the global scope's
    /// classes (`Externals::static_setters`).
    fn static_setter_call(&self, call: ExprId) -> Result<Option<ExprId>, CompilerFailure> {
        let expression = self.typed_ast.try_expr(call).map_err(arena)?;
        let TypedExprKind::Call { mangled, args, .. } = &expression.kind else {
            return Ok(None);
        };
        let [value] = args.as_slice() else {
            return Ok(None);
        };
        let of_tree =
            self.function_params.contains_key(mangled) && super::static_names::is_setter(mangled);
        Ok((of_tree || self.externals.static_setters.contains(mangled)).then_some(*value))
    }

    /// The instance of the held value `held` that the statement `kind`
    /// declares, where it is one: `const #instance_n = InstantiateFunction
    /// (#held)` (`assignments`' `converted_for_write`), with its type and
    /// value.
    fn instance_of_held(
        &self,
        kind: &'t TypedStmtKind,
        held: &str,
    ) -> Result<Option<(&'t str, &'t Type, ExprId)>, CompilerFailure> {
        let TypedStmtKind::Const {
            name, ty, value, ..
        } = kind
        else {
            return Ok(None);
        };
        if !is_role(&name.name, super::assignments::INSTANCE_TEMPORARY) {
            return Ok(None);
        }
        let TypedExprKind::InstantiateFunction { value: read, .. } =
            &self.typed_ast.try_expr(*value).map_err(arena)?.kind
        else {
            return Err(invalid("a held instance is no instantiation"));
        };
        let read = self.typed_ast.try_expr(*read).map_err(arena)?;
        if !matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == held) {
            return Err(invalid("a held instance is not of the assignment's value"));
        }
        Ok(Some((name.name.as_str(), ty, *value)))
    }

    /// The one statement of the block `id`, seen.
    fn one_in_block(&mut self, id: StmtId) -> Result<&'t TypedStmtKind, CompilerFailure> {
        once(&mut self.seen_stmts, id.0)?;
        let block = &self.typed_ast.try_stmt(id).map_err(arena)?.kind;
        let TypedStmtKind::Block(statements) = block else {
            return Err(invalid("a keyed write's branch is no block"));
        };
        let [only] = statements.as_slice() else {
            return Err(invalid("a keyed write's branch is no one store"));
        };
        once(&mut self.seen_stmts, only.0)?;
        Ok(&self.typed_ast.try_stmt(*only).map_err(arena)?.kind)
    }

    /// Whether `condition` tests the name held in `key`:
    /// `#key_n === "<name>"`.
    fn tests_key_name(&self, condition: ExprId, key: &str) -> bool {
        let Ok(test) = self.typed_ast.try_expr(condition) else {
            return false;
        };
        let TypedExprKind::Binary {
            op: submilli_front_end::BinOp::Eq,
            lhs,
            rhs,
        } = &test.kind
        else {
            return false;
        };
        let reads_key = self.typed_ast.try_expr(*lhs).is_ok_and(
            |read| matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == key),
        );
        let names = self
            .typed_ast
            .try_expr(*rhs)
            .is_ok_and(|name| matches!(name.kind, TypedExprKind::String(_)));
        reads_key && names
    }

    /// Whether the type `ty`, of an expression or a local of the function
    /// being walked, names no type parameter but the function's own (a
    /// type of the top level names none). Iterative: a type nests as deep
    /// as its limits allow; a type found so before is not walked again. In a
    /// tree with errors, TypeScript's recovery gives such types (the result of
    /// a call of too few type arguments, in the function around it).
    fn type_parameters_in_scope(&mut self, ty: &'t Type) -> Result<(), CompilerFailure> {
        let mut binders = Binders::default();
        let mut pending = vec![(ty, 0)];
        while let Some((ty, scope)) = pending.pop() {
            // Only a type outside every binder names nothing but what any
            // place of it may.
            if scope == 0 && !self.in_scope_types.insert(ty) {
                continue;
            }
            if let Type::TypeVar(name) = ty
                && !self.with_errors
                && !self.type_parameters.contains(name.as_str())
                && !binders.binds(scope, name)
            {
                return Err(invalid("a type names a type parameter outside its scope"));
            }
            binders.push_children(ty, scope, &mut pending);
        }
        Ok(())
    }

    /// A read of the member `variant` of the enum `enum_mangled`, of the
    /// value `value` and the type `ty`: an enum the tree declares, or one
    /// of the global scope the lowering read, has the member with the
    /// value, and the read is of the enum's type.
    fn enum_member(
        &self,
        ty: &Type,
        enum_mangled: &MangledName,
        variant: &str,
        value: &EnumValue,
    ) -> Result<(), CompilerFailure> {
        let (Type::NumberEnum { mangled, .. } | Type::StringEnum { mangled, .. }) = ty.peel()
        else {
            return Err(invalid("an enum member's read is not of an enum's type"));
        };
        if mangled != enum_mangled {
            return Err(invalid("an enum member's read is not of its enum's type"));
        }
        let found = match self.enums.get(enum_mangled) {
            Some(members) => members.get(variant),
            None => self
                .externals
                .enum_members
                .get(&(enum_mangled.clone(), variant.to_string())),
        };
        if found != Some(value) {
            return Err(invalid(
                "an enum member's read names no member of that value",
            ));
        }
        Ok(())
    }

    /// The union of the values of the whole enum `ty`: of the members the
    /// tree declares, or of the global scope's enum as the lowering read it.
    fn enum_values_of(&self, ty: &Type) -> Option<Type> {
        let (Type::NumberEnum { mangled, .. } | Type::StringEnum { mangled, .. }) = ty else {
            return None;
        };
        match self.enums.get(mangled) {
            Some(members) => Some(Type::union(
                members.values().map(EnumValue::literal_type).collect(),
            )),
            None => self.externals.enum_values.get(mangled).cloned(),
        }
    }

    /// The expression `id`, the child of an expression `parent` (`None` for
    /// one a statement holds), as every node of the tree is: before its
    /// parent, reached once, of a type whose type parameters are in scope,
    /// with its runtime test and its shape.
    fn node(
        &mut self,
        id: ExprId,
        parent: Option<ExprId>,
    ) -> Result<&'t submilli_front_end::typed_ast::TypedExpr, CompilerFailure> {
        if parent.is_some_and(|parent| id.0 >= parent.0) {
            return Err(invalid("an expression does not come before its parent"));
        }
        let expression = self.typed_ast.try_expr(id).map_err(arena)?;
        once(&mut self.seen_exprs, id.0)?;
        self.type_parameters_in_scope(&expression.ty)?;
        if !self
            .typed_ast
            .runtime_type_tests
            .contains_key(expression.ty.peel())
        {
            return Err(invalid("an expression's type has no runtime test"));
        }
        self.shaped(&expression.ty, "an expression's type has no shape")?;
        Ok(expression)
    }

    /// The expression `id`, the child of an expression `parent` (`None` for
    /// one a statement holds).
    fn expression(&mut self, id: ExprId, parent: Option<ExprId>) -> Result<(), CompilerFailure> {
        self.expression_at(id, parent, Place::Other)
    }

    /// Whether a read of the local `name` typed `ty` is at its own type
    /// where it is a temporary: the one declared, or, of one that holds a
    /// read that may find no value, the type written before `undefined`
    /// joined it. (That type is rebuilt from the storage, which names no
    /// alias of a union: a read at the alias is at its type, I-714.) One that
    /// holds a value TypeScript rules out, of any type, is read as the `never`
    /// the value is to TypeScript (`ruled_out`, I-984).
    fn reads_temporary(&self, name: &str, ty: &Type) -> bool {
        if is_role(name, super::ruled_out::ANY_TEMPORARY)
            && self.temporaries.get(name) == Some(&&Type::Unknown)
        {
            return *ty == Type::Never;
        }
        self.temporaries
            .get(name)
            .is_none_or(|declared| *declared == ty)
            || self
                .held_temporaries
                .get(name)
                .is_some_and(|written| written.without_aliases() == ty.without_aliases())
    }

    /// Checks the authored lists kept under the spans of the calls of the
    /// function just walked (`held_list_calls`) where they hold reads of
    /// held arguments (`#argument_<n>`, a dispatched call's, INT-030): the
    /// back end walks a list where each call of its span is, so each read
    /// names a temporary the function declares, of its type. A static
    /// member's copies lower the call at one span (`static_copies`), each
    /// declaring the held arguments under the names its member's own
    /// function does (I-424); a call around the held one at its span (its
    /// value's `ToString`, `strings`) is in the same function.
    fn held_lists_in_scope(&mut self) -> Result<(), CompilerFailure> {
        for call in std::mem::take(&mut self.held_list_calls) {
            let span = self.typed_ast.try_expr(call).map_err(arena)?.span;
            let Some(authored) =
                self.typed_ast
                    .authored_arguments
                    .get(&(span.file.0, span.start, span.end))
            else {
                continue;
            };
            for element in authored {
                let expression = self.typed_ast.try_expr(element.expr_id()).map_err(arena)?;
                let TypedExprKind::LocalRef { ident, .. } = &expression.kind else {
                    continue;
                };
                if !is_held_argument(&ident.name) {
                    continue;
                }
                if !self.temporaries.contains_key(ident.name.as_str())
                    || !self.reads_temporary(&ident.name, &expression.ty)
                {
                    return Err(invalid(
                        "a held call's authored arguments read temporaries its function does not declare",
                    ));
                }
            }
        }
        Ok(())
    }

    /// The expression `id`, the child of `parent`, in the place `place` of
    /// it: the nodes the lowering makes itself are in their places only
    /// ([`Place`]).
    fn expression_at(
        &mut self,
        id: ExprId,
        parent: Option<ExprId>,
        place: Place,
    ) -> Result<(), CompilerFailure> {
        self.enter()?;
        let expression = self.node(id, parent)?;
        // (Its type is compared with those of what it holds.)
        self.ast
            .count_steps(bytes_of(&expression.ty) / BYTES_PER_STEP);
        if matches!(
            expression.kind,
            TypedExprKind::Call { .. }
                | TypedExprKind::VirtualCall { .. }
                | TypedExprKind::SuperCtorCall { .. }
                | TypedExprKind::SuperMethodCall { .. }
                | TypedExprKind::CallClosure { .. }
                | TypedExprKind::GenericCall { .. }
                | TypedExprKind::MethodCall { .. }
                | TypedExprKind::GenericMethodCall { .. }
                | TypedExprKind::IntrinsicCall { .. }
        ) {
            self.held_list_calls.push(id);
        }
        match &expression.kind {
            TypedExprKind::Number(_) | TypedExprKind::String(_) | TypedExprKind::Boolean(_) => {}
            // A bigint literal or one an update adds (INT-020): sign-free
            // decimal digits, of a bigint's type.
            TypedExprKind::BigInt(digits) => {
                if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(invalid("a bigint literal is no sign-free decimal digits"));
                }
                if expression.ty.widen_literal() != Type::BigInt {
                    return Err(invalid("a bigint literal is not of a bigint's type"));
                }
            }
            // A regular expression literal, of the prelude's class `RegExp`
            // (SUB-2580).
            TypedExprKind::Regex { .. } => {
                let regexp = mangle::prelude("RegExp");
                if !matches!(expression.ty.peel(), Type::ClassRef { mangled, .. } if *mangled == regexp)
                {
                    return Err(invalid("a regular expression is not of the type `RegExp`"));
                }
            }
            // A tagged template's template object (CD-016, INT-045): as
            // many cooked strings as raw ones, one at least, of the type
            // `readonly string[]`, and one node a site.
            TypedExprKind::TemplateObject { cooked, raw } => {
                if cooked.is_empty() || cooked.len() != raw.len() {
                    return Err(invalid(
                        "a template object's cooked and raw strings do not match",
                    ));
                }
                if expression.ty != super::templates::template_object_type() {
                    return Err(invalid(
                        "a template object is not of the type `readonly string[]`",
                    ));
                }
                if !self
                    .template_sites
                    .insert(super::script::span_key(expression.span))
                {
                    return Err(invalid("a tagged template's site has two template objects"));
                }
            }
            // A postfix update of a local or a global (INT-020), of a
            // number's or a bigint's type, with the type of its operand's
            // read kept by the name's span; one of a property or an element
            // is INT-034's.
            TypedExprKind::PostfixUnary { op, target } => {
                let numeric = matches!(expression.ty.widen_literal(), Type::Number | Type::BigInt);
                if *op == submilli_front_end::PostfixOp::NonNullAssert || !numeric {
                    return Err(invalid("a postfix update the lowering does not produce"));
                }
                let name = match target {
                    PostfixTarget::Local { ident, .. } => {
                        self.local(&ident.name)?;
                        ident
                    }
                    PostfixTarget::Global { name, mangled, .. } => {
                        self.global(mangled)?;
                        name
                    }
                    PostfixTarget::Field { .. } | PostfixTarget::Index { .. } => {
                        return Err(invalid("a postfix update the lowering does not produce"));
                    }
                };
                let key = super::script::span_key(name.span);
                if !self.typed_ast.postfix_operand_types.contains_key(&key) {
                    return Err(invalid("a postfix update has no operand type"));
                }
                self.updated.insert(key);
            }
            // The value a script writes, or a spliced default: of its own
            // type.
            TypedExprKind::Null | TypedExprKind::Undefined => {
                let own = match expression.kind {
                    TypedExprKind::Null => Type::Null,
                    _ => Type::Undefined,
                };
                // The placeholder of what an error covers (INT-026),
                // upstream's own form: in a tree with errors only.
                let placeholder =
                    matches!(expression.kind, TypedExprKind::Null) && expression.ty == Type::Error;
                if placeholder && !self.with_errors {
                    return Err(invalid("a placeholder is in a tree without errors"));
                }
                if expression.ty != own && !placeholder {
                    return Err(invalid("`null` or `undefined` is not of its own type"));
                }
            }
            TypedExprKind::NumberEnumMember {
                enum_mangled,
                variant,
                value,
            } => self.enum_member(
                &expression.ty,
                enum_mangled,
                &variant.name,
                &EnumValue::Number(LiteralF64(*value)),
            )?,
            TypedExprKind::StringEnumMember {
                enum_mangled,
                variant,
                value,
            } => self.enum_member(
                &expression.ty,
                enum_mangled,
                &variant.name,
                &EnumValue::String(value.clone()),
            )?,
            TypedExprKind::LocalRef { ident, .. } => {
                if self.typed_ast.parameter_inputs.contains(&id) {
                    return Err(invalid(
                        "a read of a parameter's argument outside its initialization",
                    ));
                }
                self.local(&ident.name)?;
                if !self.reads_temporary(&ident.name, &expression.ty) {
                    return Err(invalid("a temporary is read at another type than its own"));
                }
            }
            TypedExprKind::GlobalRef { mangled, .. } => self.global(mangled)?,
            TypedExprKind::FunctionRef { mangled, .. } => {
                if !self.externals.function_values.contains(mangled) {
                    self.function(mangled)?;
                } else if function_types(&expression.ty).is_empty() {
                    // A function of the global scope read as a value is of
                    // its function type (`function_values`, INT-052), or,
                    // overloaded, of its signatures' intersection
                    // (`overload_sets`, CD-035).
                    return Err(invalid("a function reference of no function type"));
                }
            }
            TypedExprKind::Unary { operand, .. } => self.expression(*operand, Some(id))?,
            TypedExprKind::Binary { op, lhs, rhs } => {
                // `in` names a property by a string (INT-030).
                if *op == submilli_front_end::BinOp::In
                    && (!self
                        .typed_ast
                        .try_expr(*lhs)
                        .map_err(arena)?
                        .ty
                        .is_string_shaped()
                        || expression.ty.peel() != &Type::Boolean)
                {
                    return Err(invalid("an `in` names no property by a string"));
                }
                let place = if is_numeric_operator(*op) {
                    Place::Operand
                } else {
                    Place::Other
                };
                self.expression_at(*lhs, Some(id), place)?;
                self.expression_at(*rhs, Some(id), place)?;
            }
            TypedExprKind::Call {
                mangled,
                args,
                type_predicate,
            } => {
                let predicate = self.predicate(type_predicate.as_deref(), args.len())?;
                match self.functions.get(mangled) {
                    // A generic function is called by a `GenericCall`.
                    Some(callee) if callee.type_parameters == 0 => {
                        self.own_predicate(*callee, predicate)?;
                        if let Some(params) = self.function_params.get(mangled).copied() {
                            for (param, arg) in params.iter().zip(args) {
                                self.converted_into(&param.ty, [*arg])?;
                            }
                        }
                        self.arguments(id, callee.params, args.iter().copied())?;
                    }
                    Some(_) => return Err(invalid("a plain call of a generic function")),
                    None => {
                        let arities = self.external_function(mangled)?;
                        let passed = Passed {
                            type_arguments: 0,
                            predicate,
                            generic_defaults: &[],
                        };
                        self.external_arguments(id, arities, passed, args.iter().copied())?;
                    }
                }
            }
            // A call of a virtual package's function (`calls`'
            // `virtual_call`): of one the lowering called, at an arity it
            // called it at, of `unknown`, what the host hands back.
            TypedExprKind::VirtualCall { target, tool, args } => {
                if expression.ty != Type::Unknown {
                    return Err(invalid("a virtual call not of `unknown`"));
                }
                let arities = self
                    .externals
                    .virtual_functions
                    .get(&(target.package_name(), tool.clone()))
                    .ok_or_else(|| {
                        invalid("a virtual call names no function of a virtual package")
                    })?;
                let passed = Passed {
                    type_arguments: 0,
                    predicate: false,
                    generic_defaults: &[],
                };
                self.external_arguments(id, arities, passed, args.iter().copied())?;
            }
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate,
            } => {
                let predicate = self.predicate(type_predicate.as_deref(), args.len())?;
                result_cast(return_cast.as_ref(), &expression.ty)?;
                // A function of no type parameter is called by a `Call`.
                if type_args.is_empty() {
                    return Err(invalid(
                        "a generic call's type arguments do not match its type parameters",
                    ));
                }
                match self.functions.get(mangled) {
                    Some(callee) => {
                        if callee.type_parameters != type_args.len() {
                            return Err(invalid(
                                "a generic call's type arguments do not match its type parameters",
                            ));
                        }
                        self.own_predicate(*callee, predicate)?;
                        let callee = *callee;
                        match self.generic_rest.get(mangled).copied() {
                            Some(rest) => {
                                let args: Vec<ExprId> = args.iter().map(|arg| arg.expr).collect();
                                self.generic_arguments(id, callee.params, &args, rest)?;
                            }
                            None => {
                                self.arguments(id, callee.params, args.iter().map(|arg| arg.expr))?;
                            }
                        }
                    }
                    // A generic function of a package, or the constructor
                    // of its generic class (INT-036).
                    None => {
                        let arities = self.external_function(mangled)?;
                        let passed = Passed {
                            type_arguments: type_args.len(),
                            predicate,
                            generic_defaults: self
                                .externals
                                .generic_defaults
                                .get(mangled)
                                .map_or(&[], Vec::as_slice),
                        };
                        self.external_arguments(
                            id,
                            arities,
                            passed,
                            args.iter().map(|arg| arg.expr),
                        )?;
                    }
                }
            }
            // A closure (INT-021): of the function type of its signature,
            // each parameter a required name, nothing captured yet (the
            // capture pass's), listing the type parameters in scope. A
            // generic closure's own (INT-038) are its type's by position,
            // named as no type parameter in scope is, and in scope in its
            // signature and body.
            TypedExprKind::Closure {
                generics,
                runtime_generics,
                params,
                return_type,
                body,
                captured,
            } => {
                if !captured.is_empty() {
                    return Err(invalid("a closure the lowering does not produce"));
                }
                parameters(params)?;
                if !closure_is_of_its_type(&expression.ty, generics, params, return_type) {
                    return Err(invalid("a closure is not of the type of its signature"));
                }
                if !runtime_generics
                    .iter()
                    .map(String::as_str)
                    .eq(self.type_parameters.iter().copied())
                {
                    return Err(invalid(
                        "a closure does not list the type parameters in scope",
                    ));
                }
                let own: Vec<&'t str> = generics.names.iter().map(String::as_str).collect();
                if own.iter().any(|name| self.type_parameters.contains(name)) {
                    return Err(invalid(
                        "a closure's type parameter is named as one in scope",
                    ));
                }
                self.type_parameters.extend(own.iter().copied());
                self.type_parameter_bounds.extend(bounds_of(generics));
                let walked = self.generic_closure(id, (generics, params, return_type), body);
                for name in &own {
                    self.type_parameters.remove(name);
                    self.type_parameter_bounds.remove(name);
                }
                // What was found in scope there may name the closure's own.
                if !own.is_empty() {
                    self.in_scope_types.clear();
                }
                walked?;
            }
            // A call of a function value: of a generic function type, at
            // one type argument per type parameter (INT-038).
            TypedExprKind::CallClosure {
                callee,
                receiver,
                args,
                type_args,
            } => {
                self.expression_at(*callee, Some(id), Place::Callee)?;
                // The value passed as `this` (CD-020 (b)), evaluated after
                // the callee: any value, as JavaScript's `this` is.
                if let Some(receiver) = receiver {
                    self.expression_at(*receiver, Some(id), Place::Other)?;
                }
                let callee = self.typed_ast.try_expr(*callee).map_err(arena)?;
                // A callee typed by an alias's label is the function type
                // it names. (A script's binding has the checker's type, so
                // a callee is never kept as an alias reference.)
                let Type::Function {
                    generics,
                    params,
                    has_rest,
                    ..
                } = callee.ty.peel()
                else {
                    return Err(invalid("a closure call's callee is no function"));
                };
                if type_args.len() != generics.names.len() {
                    return Err(invalid(
                        "a closure call has another count of type arguments than its callee's type parameters",
                    ));
                }
                for type_arg in type_args {
                    self.type_parameters_in_scope(type_arg)?;
                }
                for (param, arg) in params.iter().zip(args) {
                    self.converted_into(param, [*arg])?;
                }
                // A generic callee's rest arguments are packed into the
                // array of its declared elements, as a generic function's
                // are (upstream's `pack_rest_tail`).
                match params.last() {
                    Some(rest) if *has_rest && !generics.is_empty() => {
                        self.generic_arguments(id, params.len(), args, rest)?;
                    }
                    _ => self.arguments(id, params.len(), args.iter().copied())?,
                }
            }
            // A value of a generic function type converted to a plain
            // function type, at one type argument per type parameter
            // (INT-038).
            TypedExprKind::InstantiateFunction { value, type_args } => {
                let converted = self.typed_ast.try_expr(*value).map_err(arena)?;
                // (Or an overloaded function's, of one signature's type
                // parameters, CD-035.)
                let signatures = function_types(&converted.ty);
                if signatures.is_empty() {
                    return Err(invalid("an instantiation's value is no function"));
                }
                let instantiated = signatures.iter().any(|signature| {
                    matches!(signature, Type::Function { generics, .. }
                        if !generics.is_empty() && generics.names.len() == type_args.len())
                });
                let targets = function_types(&expression.ty);
                if !instantiated
                    || targets.is_empty()
                    || targets.iter().any(Type::is_generic_function)
                {
                    return Err(invalid(
                        "an instantiation is not of a generic function to a plain function type",
                    ));
                }
                for type_arg in type_args {
                    self.type_parameters_in_scope(type_arg)?;
                }
                self.expression_at(*value, Some(id), Place::Instantiated)?;
            }
            // The rest parameter's elements of the array of a call's
            // arguments (`spreads`): `slice` from its position on.
            TypedExprKind::MethodCall {
                receiver,
                iface,
                member,
                args,
                type_predicate,
                private_name,
            } if self.typed_ast.tuple_call_spread_sources.contains(receiver) => {
                no_private_name(private_name.as_ref())?;
                // (Of a rest parameter of a type parameter's type, the
                // last spread's elements, a value of it, I-250, D-479.)
                let tail = matches!(member, Member::Named(name) if name.name == "slice")
                    && type_predicate.is_none()
                    && (rest_holds(&expression.ty)
                        || super::calls::is_generic_rest(&expression.ty));
                let [start, end] = args.as_slice() else {
                    return Err(invalid(
                        "a call's rest arguments are no tail of its arguments",
                    ));
                };
                if !tail {
                    return Err(invalid(
                        "a call's rest arguments are no tail of its arguments",
                    ));
                }
                let arities = self.method(iface, member)?;
                if !arities.iter().any(|arity| arity.params == 2) {
                    return Err(invalid("a call's arguments do not match its parameters"));
                }
                self.spread_source(*receiver, id, parent)?;
                self.spread_position(*start, id)?;
                let end_expression = self.node(*end, Some(id))?;
                if !matches!(end_expression.kind, TypedExprKind::Number(end) if end == f64::INFINITY)
                {
                    return Err(invalid(
                        "a call's rest arguments are no tail of its arguments",
                    ));
                }
            }
            TypedExprKind::MethodCall {
                receiver,
                iface,
                member,
                args,
                type_predicate,
                private_name,
            } => {
                if let (Some(owner), Member::Named(name)) = (private_name, member) {
                    self.private_access(*receiver, owner, &name.name, true)?;
                } else if private_name.is_some() {
                    return Err(invalid("a call or construct signature is no private name"));
                } else if let Member::Named(name) = member
                    && self
                        .private_members
                        .contains(&(iface, name.name.as_str(), true))
                {
                    return Err(invalid("a private method called with no class's flag"));
                }
                let passed = Passed {
                    type_arguments: 0,
                    predicate: self.predicate(type_predicate.as_deref(), args.len())?,
                    generic_defaults: &[],
                };
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
                let arities = self.method(iface, member)?;
                self.external_arguments(id, arities, passed, args.iter().copied())?;
            }
            TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                member,
                type_args,
                args,
                return_cast,
                type_predicate,
                private_name,
            } => {
                if let (Some(owner), Member::Named(name)) = (private_name, member) {
                    self.private_access(*receiver, owner, &name.name, true)?;
                } else if private_name.is_some() {
                    return Err(invalid("a call or construct signature is no private name"));
                } else if let Member::Named(name) = member
                    && self
                        .private_members
                        .contains(&(iface, name.name.as_str(), true))
                {
                    return Err(invalid("a private method called with no class's flag"));
                }
                let passed = Passed {
                    type_arguments: type_args.len(),
                    predicate: self.predicate(type_predicate.as_deref(), args.len())?,
                    generic_defaults: &[],
                };
                // A call that boxes nothing and passes no type argument is
                // a `MethodCall`.
                if type_args.is_empty()
                    && return_cast.is_none()
                    && !args.iter().any(|arg| arg.is_generic)
                {
                    return Err(invalid("a generic method call boxes nothing"));
                }
                result_cast(return_cast.as_ref(), &expression.ty)?;
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
                let arities = self.method(iface, member)?;
                self.external_arguments(id, arities, passed, args.iter().map(|arg| arg.expr))?;
            }
            TypedExprKind::IntrinsicCall { kind, args } => {
                // `JSON.stringify` takes its value, and the replacer and
                // the indent a call writes.
                let params = match kind {
                    Intrinsic::Assert => 2..=2,
                    Intrinsic::JsonParse => 1..=1,
                    Intrinsic::JsonStringify => 1..=3,
                    // A key's property name (INT-019), a concatenation's
                    // operand (INT-020).
                    Intrinsic::ToString | Intrinsic::BigIntFromString => 1..=1,
                    _ => return Err(invalid("an intrinsic the lowering does not produce")),
                };
                if !params.contains(&args.len()) {
                    return Err(invalid("a call's arguments do not match its parameters"));
                }
                // (A template's or a concatenation's generic operand is
                // viewed through its bound, as an operator's is.)
                let place = if *kind == Intrinsic::ToString {
                    Place::Operand
                } else {
                    Place::Argument
                };
                for arg in args {
                    self.expression_at(*arg, Some(id), place)?;
                }
            }
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface,
                name,
            } => {
                let key = (iface.clone(), name.name.clone());
                if !self.externals.constants.contains(&key) {
                    self.property(iface, &name.name)?;
                }
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
            }
            TypedExprKind::FieldAccess {
                receiver,
                name,
                private_name,
            } => {
                match private_name {
                    Some(owner) => self.private_access(*receiver, owner, &name.name, false)?,
                    None => self.field_of(*receiver, &name.name)?,
                }
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
            }
            // `delete` of an optional property (`deletes`, INT-035): a
            // boolean, of a field its receiver's object type declares
            // optional where the receiver is of one.
            TypedExprKind::DeleteField { receiver, name } => {
                if expression.ty != Type::Boolean {
                    return Err(invalid("a `delete` that is not of the type `boolean`"));
                }
                self.deleted_field_of(*receiver, &name.name)?;
                self.expression_at(*receiver, Some(id), Place::Other)?;
            }
            // A read of a position of the array of a call's arguments
            // (`spreads`): an argument of the call, of the parameter's type.
            TypedExprKind::IndexAccess { receiver, index }
                if self.typed_ast.call_spread_index_reads.contains(&id) =>
            {
                self.spread_source(*receiver, id, parent)?;
                self.spread_position(*index, id)?;
                self.spread_reads.insert(id);
            }
            TypedExprKind::IndexAccess { receiver, index } => {
                self.indexed(*receiver, *index, &expression.ty)?;
                self.expression_at(*receiver, Some(id), Place::Receiver)?;
                self.expression_at(*index, Some(id), Place::ElementIndex)?;
            }
            // The packed rest arguments of a call into the global scope
            // (`Place::RestArgument`), or an array literal of the script
            // (INT-019): an array of its elements' type, or, with a
            // spread, a tuple of elements of the type `unknown`.
            TypedExprKind::ArrayLiteral {
                elements,
                element_ty,
            } => {
                let spreads = elements
                    .iter()
                    .any(|element| matches!(element, TypedArrayElement::Spread(_)));
                let typed = match mutable_form(&expression.ty) {
                    Type::Array(element) => **element == *element_ty,
                    Type::Tuple(_) => spreads && *element_ty == Type::Unknown,
                    // The copy of a spread of a value of a generic rest
                    // parameter's type that the call does not instantiate
                    // (`spreads`' `Packing::Generic`, INT-050).
                    generic if is_generic_value(generic) => {
                        matches!(elements.as_slice(), [TypedArrayElement::Spread(_)])
                            && *element_ty == Type::Unknown
                    }
                    // (The rest arguments of a call the checker reported, or
                    // of a parameter's type it did, `T["a"]` of a `T` of no
                    // `a`.)
                    Type::Error | Type::Unknown => self.with_errors,
                    _ => false,
                };
                if !typed {
                    return Err(invalid(
                        "an array literal is no array of its elements' type",
                    ));
                }
                self.converted_into(
                    element_ty,
                    elements.iter().filter_map(|element| match element {
                        TypedArrayElement::Value(value) => Some(*value),
                        TypedArrayElement::Spread(_) => None,
                    }),
                )?;
                // A spread into a rest parameter's array is of a source
                // the tree lists (`call_spread_values`, INT-044).
                for element in elements {
                    if let TypedArrayElement::Spread(source) = element {
                        if self.typed_ast.call_spread_values.contains(source) {
                            self.spread_values.insert(*source);
                        } else if place == Place::RestArgument {
                            return Err(invalid("a packed rest argument holds a spread"));
                        }
                    }
                }
                for element in elements {
                    self.expression(element.expr_id(), Some(id))?;
                }
            }
            TypedExprKind::TupleLiteral {
                elements,
                element_types,
            } => {
                // (Of no variadic tuple's type, whose elements a literal
                // of no spread does not make, INT-091.)
                if !matches!(mutable_form(&expression.ty), Type::Tuple(tuple)
                    if tuple.elements == *element_types && tuple.variadic.is_none())
                    || elements.len() != element_types.len()
                {
                    return Err(invalid(
                        "a tuple literal is no tuple of its elements' types",
                    ));
                }
                for element in elements {
                    self.expression(*element, Some(id))?;
                }
            }
            TypedExprKind::ObjectLiteral { members, fields } => {
                self.object_literal(&expression.ty, members, fields)?;
                // One of fields is built with its layout, which its type
                // need not be (a method's field, INT-039): upstream's
                // `object_literal_layout`.
                if !fields.is_empty() {
                    let layout = submilli_front_end::typed_ast::object_literal_layout(
                        &expression.ty,
                        fields,
                    );
                    self.shaped(&layout, "an object literal's layout has no shape")?;
                }
                for member in members {
                    for child in member.expressions() {
                        self.expression(child, Some(id))?;
                    }
                }
            }
            // The view of a receiver (through its type parameter's bound,
            // as an intersection's part, as a dispatch group's values), or
            // of an object literal built by name as its own type.
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } => {
                let viewed = self.typed_ast.try_expr(*value).map_err(arena)?;
                let mut value_place = Place::Other;
                if viewed.ty == Type::Error {
                    // The view of a placeholder (INT-026), as what the value
                    // it stands for would be viewed as: in a tree with errors
                    // only, as the placeholder is.
                    if *target_ty != expression.ty {
                        return Err(invalid("a cast that is no view of a placeholder"));
                    }
                }
                // A cast a script wrote (`casts`): of the cast's type, its
                // check none (TypeScript's assignability proved it) or the
                // cast's type, and no cast to the value's own type, which
                // is the value.
                else if matches!(viewed.kind, TypedExprKind::VirtualCall { .. }) {
                    // The test of what a virtual package's function handed
                    // back (`calls`' `virtual_call`): checked at the cast's
                    // type, of the call's `unknown`.
                    if check.as_deref() != Some(target_ty) || *target_ty != expression.ty {
                        return Err(invalid("a virtual call's result not checked at its type"));
                    }
                } else if self.externals.cast_calls.contains(value) {
                    // The result of a member's call through a written cast
                    // to a type the member's is assignable to, viewed as the
                    // cast's result, which that assignability proves: with
                    // no check, of the call's own type, to another.
                    if check.is_some() || *target_ty != expression.ty || viewed.ty == *target_ty {
                        return Err(invalid("a cast that is no view of a call through a cast"));
                    }
                } else if self.externals.widened_chains.contains(value) {
                    // The value of an optional chain whose `?.`s all find one,
                    // viewed as the chain's type, which has the `undefined`
                    // TypeScript gives it too (I-612): with no check.
                    let widened = Type::union(vec![viewed.ty.clone(), Type::Undefined]);
                    if check.is_some()
                        || *target_ty != expression.ty
                        || target_ty.without_aliases() != widened.without_aliases()
                    {
                        return Err(invalid("a cast that is no view of an optional chain"));
                    }
                } else if self.externals.loop_keys.contains(value) {
                    // The keys a `for…in` iterates, strings, viewed as the
                    // type of its key (I-611): with no check. (Of a
                    // program with errors, any: `keyof Pick<T, K>` of no `T`.)
                    let keys = Type::Array(Box::new(Type::String));
                    if check.is_some()
                        || *target_ty != expression.ty
                        || viewed.ty != keys
                        || !matches!(target_ty, Type::Array(key)
                            if is_loop_key(key) || self.with_errors)
                    {
                        return Err(invalid("a cast that is no view of a loop's keys"));
                    }
                } else if self.externals.packed_views.contains(value) {
                    // A rest parameter's tuple of the arguments' own types
                    // viewed as the rest's union, which TypeScript's
                    // assignability proves: with no check, of a tuple
                    // literal or an array literal, to a union; or, of
                    // arguments of no one tuple, their array of `unknown`
                    // elements with a spread (a copy of a union's value,
                    // I-409, D-485); or the tail of the array of a call's
                    // arguments (`spreads`), of either type.
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !is_packed_view(self.typed_ast, viewed)
                        || !matches!(target_ty.peel(), Type::Union(_))
                    {
                        return Err(invalid("a cast that is no view of a packed rest tuple"));
                    }
                    // (The packed literal is where its view is: a call's
                    // packed rest argument holds no spread the tree does
                    // not list.)
                    value_place = place;
                    self.packed_view_parents.insert(id, parent);
                } else if self.externals.unreached_casts.contains(value) {
                    // (Checked at its type, but of a type with a part a
                    // cast's check does not test, `casts`' `untested_part`:
                    // the branch is one no instance of the class reaches.)
                    let unchecked_primitive = check.is_none() && is_primitive_target(target_ty);
                    if *target_ty != expression.ty
                        || check.as_deref().is_some_and(|check| check != target_ty)
                        || unchecked_primitive
                        || !self.views_unreached_this(viewed)
                    {
                        return Err(invalid(
                            "a checked cast that is no view of `this` in a branch no value reaches",
                        ));
                    }
                } else if self.externals.narrowed_statics.contains(&id) {
                    if *target_ty != expression.ty
                        || !check.as_deref().is_some_and(|check| {
                            super::casts::tests_classes_of(check, target_ty, 1)
                        })
                        || viewed.ty == *target_ty
                        || !matches!(&viewed.kind, TypedExprKind::LocalRef { ident, .. }
                            if is_role(&ident.name, super::static_shadows::NARROWED_TEMPORARY))
                    {
                        return Err(invalid(
                            "a cast that is no check of an inherited static a field narrows",
                        ));
                    }
                } else if self.externals.wider_values.contains(value) {
                    // (One that carries a missing value: with room for it.)
                    let widened = self.typed_ast.widened_missing_reads.get(&id);
                    let with_room = |tested: Type| match widened {
                        Some(_) => Type::union(vec![tested, Type::Undefined]),
                        None => tested,
                    };
                    let written = widened.unwrap_or(target_ty);
                    let tested = with_room(super::stale_reads::tested_as(written));
                    // (Of a union that is falsy by its `false` alone, that one.)
                    let exact =
                        matches!(written, Type::Union(_)).then(|| with_room(written.clone()));
                    if check
                        .as_deref()
                        .is_some_and(|check| *check != tested && Some(check) != exact.as_ref())
                        || *target_ty != expression.ty
                        || viewed.ty == *target_ty
                    {
                        return Err(invalid(
                            "a cast that is no test of a value TypeScript rules out",
                        ));
                    }
                } else if self.externals.held_types.contains(&id) {
                    // (Of a read that may find no value, its type as written
                    // where the one with `undefined` is none of these: a type
                    // parameter's view by a bound that is a union itself.)
                    let own = super::stale_reads::held_type(&viewed.ty).or_else(|| {
                        let written = self.typed_ast.widened_missing_reads.get(value)?;
                        super::stale_reads::held_type(written)
                    });
                    if check.is_some()
                        || *target_ty != expression.ty
                        || own.is_none_or(|own| {
                            own != *target_ty && *target_ty != super::stale_reads::any_primitive()
                        })
                    {
                        return Err(invalid("a value held to a type it does not have"));
                    }
                    // (A type parameter's value is viewed through its bound,
                    // as any operand's.)
                    value_place = Place::Operand;
                } else if self.externals.member_casts.contains(&id) {
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !super::member_casts::is_view_of_steps(viewed, target_ty, |held| {
                            self.tested_steps.get(held)
                        })
                    {
                        return Err(invalid(
                            "a cast that is no view of a value tested by its members",
                        ));
                    }
                } else if self.externals.casts.contains(&id) {
                    // (The right operand of an operator typed `false` or
                    // `true`, tested as any boolean: `conditions`'
                    // `left_out_operand`.)
                    // (By the members TypeScript knows, and an intersection
                    // with a class by its parts: `casts`' `with_class_tests`.)
                    let tested = self
                        .externals
                        .checks_by_members
                        .get(&id)
                        .filter(|_| super::elements::holds_mapped_intersection(target_ty))
                        .unwrap_or(target_ty);
                    let tests_its_type = check.as_deref().is_none_or(|check| {
                        check == target_ty
                            || *check == super::stale_reads::tested_as(target_ty)
                            || super::casts::tests_classes_of(
                                check,
                                &super::casts::check_of(tested, &mut |of| self.enum_values_of(of)),
                                1,
                            )
                    });
                    // (One to the operand's own type tests what an empty
                    // array's holder gave it, D-2013.)
                    let is_of_no_use =
                        viewed.ty == *target_ty && (check.is_none() || *target_ty == Type::Never);
                    // (Of an enum that declares a member twice, TypeScript's
                    // TS2300, the test has both of its values.)
                    let tests_its_type = tests_its_type || self.with_errors;
                    if *target_ty != expression.ty || !tests_its_type || is_of_no_use {
                        return Err(invalid("a written cast that is not of its type"));
                    }
                } else if let TypedExprKind::ObjectLiteral { members, fields } = &viewed.kind {
                    // An object literal of no object type, built by name as
                    // `{}` (`literals`, INT-032): viewed as its own type,
                    // with no check, wherever it is; of an object type, one
                    // the lowering lists as generic (I-476, I-613).
                    let spreads = members
                        .iter()
                        .any(|member| matches!(member, TypedObjectMember::Spread { .. }));
                    if check.is_some()
                        || *target_ty != expression.ty
                        || (matches!(target_ty, Type::Object { .. })
                            && !self.externals.generic_objects.contains(value))
                        || !is_empty_object(&viewed.ty)
                        || !fields.is_empty()
                        || !spreads
                    {
                        return Err(invalid("a cast that is no view of a literal built by name"));
                    }
                } else if let TypedExprKind::LocalRef { ident, .. } = &viewed.kind
                    && is_role(&ident.name, super::instantiated_parts::GENERIC_TEMPORARY)
                {
                    // The held value of an instantiation expression
                    // (`instantiated_parts`, INT-101) viewed as its function,
                    // which is instantiated, where its test found one, and
                    // as its other values where it found none: the
                    // refinement of its own type, with no check; or, held as
                    // `unknown`, a function of the signature and any
                    // function, and these values, which that type does not
                    // tell.
                    let is_function = self.proven_tags.iter().rev().find_map(|(held, tag, is)| {
                        (*held == ident.name.as_str() && *tag == TypeofTagKind::Function)
                            .then_some(*is)
                    });
                    let instantiated = place == Place::Instantiated;
                    let fits = if viewed.ty == Type::Unknown {
                        *target_ty != Type::Unknown
                            && (!instantiated || is_beside_any_function(target_ty))
                    } else {
                        matches!(target_ty, Type::Refined { original, .. } if **original == viewed.ty)
                    };
                    if check.is_some()
                        || !fits
                        || *target_ty != expression.ty
                        || is_function != Some(instantiated)
                    {
                        return Err(invalid(
                            "a cast that is no view of an instantiation's held value",
                        ));
                    }
                } else if let TypedExprKind::InstantiateFunction { .. } = &viewed.kind {
                    // The instance of a function that has other parts or
                    // members (`instantiated_parts`, INT-101) viewed as the
                    // type of it with these: with no check, an intersection
                    // that the instance is a part of.
                    let holds_part = matches!(target_ty.peel(),
                        Type::Intersection(parts) if parts.contains(&viewed.ty));
                    if check.is_some() || *target_ty != expression.ty || !holds_part {
                        return Err(invalid("a cast that is no view of a function's instance"));
                    }
                } else if place == Place::Instantiated
                    && matches!(viewed.ty.peel(), Type::InterfaceRef { .. })
                {
                    // An instantiated value of an interface with a generic
                    // call signature viewed as that signature's generic
                    // function type (`generic_values`' `interface_signature_value`,
                    // I-470), as its call views it
                    // (`interface_signature_view`): with no check (the
                    // instantiation holds its value to a generic function
                    // type). A type parameter's value bound by such an
                    // interface is its view through the bound, an
                    // instantiated value's.
                    if check.is_some() || *target_ty != expression.ty {
                        return Err(invalid(
                            "a cast that is no view of an interface's generic call signature",
                        ));
                    }
                    if matches!(viewed.kind, TypedExprKind::Cast { .. }) {
                        value_place = Place::Instantiated;
                    }
                } else if place == Place::Instantiated && instantiated_access(&viewed.ty) {
                    // An instantiated value of a generic indexed access (or
                    // one made non-nullable) viewed through its base
                    // constraint, a generic function type (`generic_values`,
                    // I-470), as a receiver's is (`Place::Operand`): the
                    // refinement of the value's own type, with no check (the
                    // instantiation holds the refinement to a generic
                    // function type).
                    let of_viewed = matches!(target_ty, Type::Refined { original, .. } if **original == viewed.ty);
                    if check.is_some() || !of_viewed || *target_ty != expression.ty {
                        return Err(invalid(
                            "a cast that is no view of an instantiated indexed access",
                        ));
                    }
                } else if place == Place::Instantiated {
                    // An instantiated value of a type parameter (or of
                    // one made non-nullable, `NonNullable<F>`) viewed
                    // through its bound, a generic function type
                    // (`generic_values`, I-414): the refinement of the
                    // value's own type, with no check. (The instantiation
                    // asks the generic function type of the cast's type.)
                    let of_viewed = matches!(target_ty, Type::Refined { original, .. } if **original == viewed.ty);
                    // (Through the type parameter's bound, without its
                    // `null`, `undefined` and `void`.)
                    // (Of an intersection, a type parameter's or not, by one
                    // of its parts or of its bound's (`instantiated_parts`):
                    // the instantiation asks a generic function of it.)
                    let of_bound = match target_ty {
                        Type::Refined { ty, .. }
                            if instantiated_parameter(&viewed.ty).is_some() =>
                        {
                            self.is_present_bound(&viewed.ty, ty)
                        }
                        // (Of a conditional type, by its constraint, which
                        // the validator does not know.)
                        Type::Refined { ty, .. } => {
                            is_generic_value(&viewed.ty)
                                || is_conditional_value(&viewed.ty)
                                || views_part(&viewed.ty, target_ty)
                                || self.views_one_function(&viewed.ty, ty)
                        }
                        _ => false,
                    };
                    if check.is_some() || !of_viewed || !of_bound || *target_ty != expression.ty {
                        return Err(invalid("a cast that is no view of an instantiated value"));
                    }
                } else if place == Place::Iterated {
                    // A `for…of`'s iterated value viewed through its bound
                    // (a value the contract keeps in the erased slot), or an
                    // intersection, or a bound that is one, as its iterable
                    // part (`loops`, INT-022), whose value is then the
                    // bound's view: the refinement of the value's own type,
                    // with no check.
                    let of_viewed = matches!(target_ty, Type::Refined { original, .. } if **original == viewed.ty);
                    let through_bound = super::loops::is_viewed_through_bound(&viewed.ty);
                    let as_parts = matches!(
                        super::loops::iterated_parts(&viewed.ty),
                        super::loops::Parts::View(parts)
                            if matches!(target_ty, Type::Refined { ty, .. } if **ty == parts)
                    );
                    if check.is_some()
                        || !of_viewed
                        || !(through_bound || as_parts)
                        || *target_ty != expression.ty
                    {
                        return Err(invalid("a cast that is no view of an iterated value"));
                    }
                    if matches!(viewed.kind, TypedExprKind::Cast { .. }) {
                        value_place = Place::Iterated;
                    }
                } else if let Some((whole, view)) = self.written_view(*value, viewed, id, target_ty)
                    && place == Place::Operand
                    && (is_generic_value(whole)
                        || (holds_generic_value(whole) && matches!(view, Type::Refined { .. })))
                {
                    // An operand's view through its bound (an update's held
                    // read among them): the refinement of the value's own
                    // type, a type parameter's or a generic intersection's,
                    // or a union that holds one (I-216), by its bound. (Of a
                    // read that may find no value, both as they are written.)
                    let of_viewed =
                        matches!(view, Type::Refined { original, .. } if **original == *whole);
                    if check.is_some() || !of_viewed || *target_ty != expression.ty {
                        return Err(invalid("a cast that is no operand's view through a bound"));
                    }
                } else if let TypedExprKind::LocalRef { ident, .. } = &viewed.kind
                    && is_role(&ident.name, super::assignments::UPDATED_TEMPORARY)
                {
                    // The view of an update's held read as the numbers or
                    // the bigints it holds (`assignments`' `mixed_step`,
                    // I-189), which its branch's test proved.
                    let viewed_tag = typeof_tag_of(target_ty);
                    let tested = self
                        .proven_tags
                        .iter()
                        .filter(|(held, _, _)| *held == ident.name.as_str())
                        .collect::<Vec<_>>();
                    let admitted = !tested.is_empty()
                        && tested
                            .iter()
                            .all(|(_, tag, is)| (*tag == viewed_tag) == *is);
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !holds(&viewed.ty, target_ty)
                        || !admitted
                    {
                        return Err(invalid("a cast that is no view of an update's read"));
                    }
                } else if matches!(viewed.kind, TypedExprKind::Closure { .. })
                    && matches!(target_ty, Type::Union(members) | Type::Intersection(members)
                        if members.contains(&viewed.ty))
                {
                    // The view of an unbound method's closure, read off a
                    // union's values of one interface, as the union of the
                    // method's types at each (`function_values`, INT-052),
                    // or off an intersection, of its types at the parts:
                    // with no check, as one of the union's.
                    if check.is_some() || *target_ty != expression.ty {
                        return Err(invalid("a cast that is no view of an unbound method"));
                    }
                } else if place == Place::Callee && self.externals.cast_field_views.contains(value)
                {
                    // The held field function of a dispatched group's call
                    // through a cast that passes arguments past the
                    // member's parameters, viewed as the cast's signature's
                    // function type (`dispatch`'s `cast_field_view`,
                    // I-416), which the script's cast proves: with no
                    // check, of a function type, or a `never` field's, to
                    // another.
                    if check.is_some()
                        || *target_ty != expression.ty
                        || viewed.ty == *target_ty
                        || !matches!(target_ty, Type::Function { .. })
                        || !matches!(viewed.ty.peel(), Type::Function { .. } | Type::Never)
                    {
                        return Err(invalid(
                            "a cast that is no view of a field's function through a cast",
                        ));
                    }
                    // (Its value the callee's, a view itself where the
                    // field's type is a union's or a type parameter's.)
                    if matches!(viewed.kind, TypedExprKind::Cast { .. }) {
                        value_place = Place::Callee;
                    }
                } else if place == Place::Callee && leaves_arguments_out(&viewed.ty, target_ty) {
                    // The view of a function's value at the arguments of a
                    // call that leaves some out (`passed_arguments`): with no check. Its value is
                    // the callee's, a view itself where the function is a
                    // part or the bound of what the callee is.
                    if check.is_some() || *target_ty != expression.ty {
                        return Err(invalid("a cast that is no view at a call's arguments"));
                    }
                    if matches!(viewed.kind, TypedExprKind::Cast { .. }) {
                        value_place = Place::Callee;
                    }
                } else if place == Place::Callee
                    && (matches!(viewed.ty.peel(), Type::InterfaceRef { .. })
                        || is_union_with_interface_member(&viewed.ty)
                        || is_intersection_with_interface_part(&viewed.ty)
                            && matches!(target_ty, Type::Function { .. }))
                {
                    // The view of a held field function of an interface
                    // with a call signature as that signature's function
                    // type, which a dispatched group's call calls with its
                    // receiver (`dispatch`'s `interface_signature_view`,
                    // CD-020 (b), I-271): with no check, a function type.
                    // So is an intersection with such an interface, whose
                    // call signature the call resolved to (I-2042).
                    // So is a union with such an interface member, viewed as
                    // its union signature's function type where the call
                    // passes a receiver (`callees`, I-350).
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !matches!(target_ty, Type::Function { .. })
                    {
                        return Err(invalid(
                            "a cast that is no view of an interface's call signature",
                        ));
                    }
                    // A type parameter's value viewed through its bound
                    // (`F extends NumFn`, `dispatch`'s
                    // `held_callee_through_bound`): that view is the
                    // callee's too.
                    if matches!(viewed.kind, TypedExprKind::Cast { .. }) {
                        value_place = Place::Callee;
                    }
                } else if place == Place::Callee
                    && (is_union_of_callables(&viewed.ty)
                        || has_overloads(&viewed.ty) && matches!(target_ty, Type::Function { .. }))
                {
                    // The view of a value of a union of function types as
                    // the function type of the call's signature (`callees`,
                    // INT-042): with no check, as upstream casts it. Its
                    // value is the callee's: a type parameter's is its view
                    // through its bound. So is a field's value of several
                    // function types, no one of which has the call, which
                    // passes a receiver (`dispatch`'s `held_field_call`).
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !matches!(target_ty, Type::Function { .. })
                    {
                        return Err(invalid("a cast that is no view of a union callee"));
                    }
                    value_place = Place::Callee;
                } else if place == Place::Callee {
                    // A callee's view through its bound (`callees`): the
                    // refinement of a type parameter's or a generic
                    // intersection's own type, with no check; or of an
                    // intersection by its function part (I-249), one of
                    // several at the call's arguments (`overload_sets`).
                    let of_viewed = matches!(target_ty, Type::Refined { original, .. } if **original == viewed.ty);
                    let as_function = matches!(target_ty.peel(), Type::Function { .. })
                        && (views_part(&viewed.ty, target_ty)
                            || views_function_at_arguments(&viewed.ty, target_ty));
                    if check.is_some()
                        || !of_viewed
                        || !(is_generic_value(&viewed.ty)
                            || is_conditional_value(&viewed.ty)
                            || as_function)
                        || *target_ty != expression.ty
                    {
                        return Err(invalid("a cast that is no callee's view"));
                    }
                    // A function part's view of a type parameter's value
                    // viewed through its bound (`F extends T & { … }`,
                    // INT-053): that value is the callee's view too.
                    if matches!(viewed.kind, TypedExprKind::Cast { .. }) {
                        value_place = Place::Callee;
                    }
                } else if let Type::ClassRef { mangled, .. } = target_ty
                    && let TypedExprKind::LocalRef { ident, .. } = &viewed.kind
                    && (is_held_receiver(&ident.name)
                        || (is_role(&ident.name, super::member_writes::OBJECT_TEMPORARY)
                            && self
                                .proven_classes
                                .iter()
                                .any(|(held, _, _)| *held == ident.name.as_str())))
                    && !self.every_instance_extends(&viewed.ty, mangled)
                {
                    // The view of a dispatch's or a write's held receiver as
                    // the instance of a class (`dispatch`'s `Reading::Class`,
                    // `class_writes`, INT-065): with no check, as one of the
                    // values the enclosing tests admit, each an instance of
                    // the class.
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !self.proves_instance(&ident.name, &viewed.ty, target_ty)
                    {
                        return Err(invalid(
                            "a cast that is no view of a class's instance its test proved",
                        ));
                    }
                } else if let Type::ClassRef { mangled, .. } = target_ty
                    && self.every_instance_extends(&viewed.ty, mangled)
                {
                    // The view of a union of instances of classes that each
                    // are or extend one class as its instance (`classes`'
                    // `view_class_receiver`, I-328), of a receiver, of one
                    // held (a dispatch's, a write's) or of one held while
                    // its key runs: with no check, an upcast.
                    if check.is_some() || *target_ty != expression.ty {
                        return Err(invalid("a cast that is no class's view of a union"));
                    }
                } else if is_generic_overload_set(&viewed.ty) && views_part(&viewed.ty, target_ty) {
                    // An overloaded function's value viewed as the overload
                    // it is received as (`overload_sets`, CD-035), wherever
                    // it flows: with no check, one of its parts, which has
                    // no type parameters (one that has is instantiated).
                    if check.is_some()
                        || *target_ty != expression.ty
                        || target_ty.peel().is_generic_function()
                    {
                        return Err(invalid("a cast that is no view of an overload"));
                    }
                } else if place == Place::Operand
                    && matches!(target_ty, Type::Refined { original, ty }
                        if **original == viewed.ty && matches!(**ty, Type::ClassRef { .. }))
                    && views_part(&viewed.ty, target_ty)
                {
                    // The view of an intersection that `instanceof` narrowed
                    // (`(() => C) & C`) as its class's instance, held while
                    // a write's key runs: with no check, one of its parts.
                    if check.is_some() || *target_ty != expression.ty {
                        return Err(invalid("a cast that is no view of an instance part"));
                    }
                } else if place != Place::Receiver {
                    return Err(invalid("a cast that is no receiver's view"));
                } else if let TypedExprKind::LocalRef { ident, .. } = &viewed.kind
                    && (is_held_receiver(&ident.name)
                        || (is_role(&ident.name, super::member_writes::OBJECT_TEMPORARY)
                            && self
                                .proven_classes
                                .iter()
                                .any(|(held, _, _)| *held == ident.name.as_str())))
                {
                    // The view of a dispatch's held receiver as the values
                    // of one of its groups (`dispatch`, INT-030): with no
                    // check, as a type the receiver's union holds. Its
                    // branch's test proved the view's tag (the final
                    // branch, the objects'). A write's by class views its
                    // held receiver as the objects of no class so too
                    // (`class_writes`, INT-065).
                    let viewed_tag = typeof_tag_of(target_ty);
                    let admitted = self
                        .proven_tags
                        .iter()
                        .filter(|(held, _, _)| *held == ident.name.as_str())
                        .all(|(_, tag, is)| (*tag == viewed_tag) == *is);
                    // Under a test of the held receiver's class, a view of a
                    // class's instance (refined, `this & { … }`) is held to
                    // the tests as a class's view is.
                    let under_class_test = self
                        .proven_classes
                        .iter()
                        .any(|(held, _, _)| *held == ident.name.as_str());
                    let parts = class_parts(target_ty);
                    let class_unproven = under_class_test
                        && !parts.is_empty()
                        && !self.proves_instance(&ident.name, &viewed.ty, target_ty);
                    // A test that proved a class's instance admits no view as
                    // what is no class of its chain (an object type).
                    let tested_otherwise = self
                        .proven_classes
                        .iter()
                        .filter(|(held, _, is)| *is && *held == ident.name.as_str())
                        .any(|(_, tested, _)| {
                            !parts.iter().any(|(part, _)| {
                                part == tested
                                    || self.is_ancestor(part, tested)
                                    || self.is_ancestor(tested, part)
                            })
                        });
                    // (A group of every value of a refined receiver views it
                    // as itself: a value of TypeScript's `this & Other`, the
                    // class's instance refined by its part, I-476.)
                    let own = viewed.ty == *target_ty && matches!(target_ty, Type::Refined { .. });
                    // (The instance its class's test proved, of a receiver
                    // read through its bound: at the type arguments of every
                    // value of that class, `Readonly<T> | Set<string>`.)
                    let class_proven = matches!(
                        target_ty,
                        Type::Refined { original, ty }
                            if **original == viewed.ty && matches!(**ty, Type::ClassRef { .. })
                    ) && under_class_test
                        && !class_unproven;
                    // (One of the values themselves, an intersection with a
                    // generic one, `T & { v: number }`, as the tree writes
                    // it.)
                    let is_member = is_part_of(&viewed.ty, target_ty);
                    // A test of the held receiver's kind of object admits
                    // the views of its values alone: an array's (a value of
                    // an object type that an array is, as `unknown[]`,
                    // I-299), a byte array's (as `Uint8Array`), and, where
                    // it fails, no such view (INT-120).
                    let view_kind = object_kind(target_ty);
                    let kinds = self
                        .proven_kinds
                        .iter()
                        .filter(|(held, _, _)| *held == ident.name.as_str());
                    // (Of an intersection of two kinds, `Uint8Array & []`, the
                    // test is of one, and the view may be as the other.)
                    let is_of_kind = |kind: &ObjectKind| {
                        matches!(target_ty, Type::Refined { original, .. }
                            if matches!(unlabeled(original), Type::Intersection(parts)
                                if parts.iter().any(|part| object_kind(part) == Some(*kind))))
                    };
                    let kind_admitted = kinds.clone().all(|(_, kind, is)| {
                        (view_kind == Some(*kind)) == *is || *is && is_of_kind(kind)
                    });
                    let kind_proven = kinds
                        .clone()
                        .any(|(_, kind, is)| *is && view_kind == Some(*kind))
                        && is_kind_view(target_ty);
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !(own
                            || class_proven
                            || is_member
                            || holds(&viewed.ty, target_ty)
                            || kind_proven
                            || (is_kind_view(target_ty) && self.externals.kind_views.contains(&id))
                            // (A member by its alias in the held value's
                            // type, written out in the view.)
                            || self.is_present_view_by_aliases(&viewed.ty, target_ty))
                        || !admitted
                        || !kind_admitted
                        || class_unproven
                        || tested_otherwise
                    {
                        return Err(invalid("a cast that is no view of a held receiver"));
                    }
                } else if let TypedExprKind::LocalRef { ident, .. } = &viewed.kind
                    && is_role(&ident.name, super::patterns::PATTERN_TEMPORARY)
                    && self.externals.kind_views.contains(&id)
                {
                    // The view of a parameter's nested pattern's value, which
                    // the tests around it proved of a kind, as that kind
                    // (`pattern_reads`' `hidden_length`): with no check.
                    let is_kind = is_kind_view(target_ty) || *target_ty == Type::String;
                    if check.is_some() || *target_ty != expression.ty || !is_kind {
                        return Err(invalid("a cast that is no view of a pattern's value"));
                    }
                } else if let TypedExprKind::LocalRef { ident, .. } = &self.unnarrowed(viewed)?.kind
                    && is_role(&ident.name, super::patterns::PATTERN_TEMPORARY)
                    && matches!(target_ty, Type::Object { .. })
                {
                    // The view of a parameter's nested pattern's value with
                    // the property its type has none of, read by the name of
                    // a defaulted element (`pattern_reads`'
                    // `unknown_property_read`, I-2786): with no check, the
                    // object's own fields and that one, which may be absent.
                    // (Of a value with a default, its narrowed read.)
                    if check.is_some()
                        || *target_ty != expression.ty
                        || !adds_one_optional_field(&viewed.ty, target_ty)
                    {
                        return Err(invalid("a cast that is no view of a pattern's value"));
                    }
                } else {
                    // The refinement of the value's own type, a type
                    // parameter, a generic intersection or a deferred
                    // conditional type (I-598), by its bound or
                    // a part of it (INT-033), or a union that holds one by
                    // its members' views (`Omit<T, "v"> | Partial<U>`,
                    // I-462); or of an intersection by one of its parts
                    // (INT-031).
                    let viewed = &viewed.ty;
                    let of_viewed = matches!(target_ty, Type::Refined { original, .. } if **original == *viewed);
                    if check.is_some()
                        || !of_viewed
                        || !(is_generic_value(viewed)
                            || holds_generic_value(viewed)
                            || holds_conditional_value(viewed)
                            || views_part(viewed, target_ty)
                            || views_parts(viewed, target_ty))
                        || *target_ty != expression.ty
                    {
                        return Err(invalid("a cast that is no view through a bound"));
                    }
                }
                self.expression_at(*value, Some(id), value_place)?;
            }
            // The temporaries of a dispatch by a value's run-time tag
            // (`dispatch`, INT-030): each a `Const` of a name no source
            // has, in a scope of the sequence's own, then the value.
            // A guarded local's use (`guarded`, INT-072): the test of its
            // flag, then the use.
            TypedExprKind::Sequence { stmts, result }
                if let [test] = stmts.as_slice()
                    && self.is_guard_test(*test)? =>
            {
                self.statement(*test, None)?;
                self.expression(*result, Some(id))?;
            }
            TypedExprKind::Sequence { stmts, result } => {
                // An optional chain's held form (`chains`, INT-062): its
                // one held value, tested by its value's `Ternary`.
                if let Some(test) = self.chain_form(stmts, *result, &expression.ty)? {
                    match self.kept_tests_of(test)? {
                        Some(kept) => self.kept_tests.extend(kept),
                        None => {
                            self.chain_tests.insert(test);
                        }
                    }
                }
                self.scopes.push(Vec::new());
                let walked = self
                    .held_values(stmts)
                    .and_then(|()| self.expression(*result, Some(id)));
                self.leave_scope();
                walked?;
            }
            TypedExprKind::Ternary { cond, then_, else_ }
                if let Some(present) = self.kept_tests.remove(&id) =>
            {
                // A test of a held form that keeps its value where it is
                // absent (I-414), which `chain_form` checked: the held value
                // is present past the last.
                self.converted_into(&expression.ty, [*then_, *else_])?;
                let Some((held, _, _)) = self.held_comparison(*cond)? else {
                    return Err(invalid("an optional chain's held value is not tested"));
                };
                self.expression(*cond, Some(id))?;
                self.expression(*then_, Some(id))?;
                if present {
                    self.present_chains.push(held);
                }
                let else_valid = self.expression(*else_, Some(id));
                if present {
                    self.present_chains.pop();
                }
                else_valid?;
            }
            // The argument at a position of the array of a call's arguments,
            // or the parameter's default for none (`spreads`, INT-155).
            TypedExprKind::Ternary { cond, then_, else_ }
                if self.typed_ast.call_spread_index_reads.contains(then_) =>
            {
                self.converted_into(&expression.ty, [*then_, *else_])?;
                self.spread_choice(id, parent, *cond, *then_)?;
                self.expression(*else_, Some(id))?;
            }
            TypedExprKind::Ternary { cond, then_, else_ } => {
                self.converted_into(&expression.ty, [*then_, *else_])?;
                // The test of an optional chain's held value (`chains`):
                // the value of its held form, whose rest reads it present.
                let chain = self.chain_test(*cond)?;
                if chain.is_some() && !self.chain_tests.remove(&id) {
                    return Err(invalid("an optional chain's test outside its held form"));
                }
                self.expression(*cond, Some(id))?;
                // A dispatch's branch on a held receiver's tag (`dispatch`):
                // its `then` holds the tested values, its `else` the others
                // (INT-030).
                let class_test = self.held_class_test(*cond)?;
                match self.held_tag_test(*cond)? {
                    _ if let Some(held) = chain => {
                        self.expression(*then_, Some(id))?;
                        self.present_chains.push(held);
                        let else_valid = self.expression(*else_, Some(id));
                        self.present_chains.pop();
                        else_valid?;
                    }
                    Some((held, tag)) => {
                        self.proven_tags.push((held, tag, true));
                        let then_valid = self.expression(*then_, Some(id));
                        self.proven_tags.pop();
                        then_valid?;
                        self.proven_tags.push((held, tag, false));
                        let else_valid = self.expression(*else_, Some(id));
                        self.proven_tags.pop();
                        else_valid?;
                    }
                    // A dispatch's branch on a held receiver's class
                    // (`dispatch`'s `Reading::Class`, INT-065).
                    None if let Some((held, class)) = class_test => {
                        self.proven_classes.push((held, class, true));
                        let then_valid = self.expression(*then_, Some(id));
                        self.proven_classes.pop();
                        then_valid?;
                        self.proven_classes.push((held, class, false));
                        let else_valid = self.expression(*else_, Some(id));
                        self.proven_classes.pop();
                        else_valid?;
                    }
                    // A dispatch's branch on a held receiver's kind of
                    // object (`dispatch`'s `Test::Array`, `Test::Bytes`,
                    // INT-120).
                    None if let Some((held, kind)) = self.held_kind_test(*cond)? => {
                        self.proven_kinds.push((held, kind, true));
                        let then_valid = self.expression(*then_, Some(id));
                        self.proven_kinds.pop();
                        then_valid?;
                        self.proven_kinds.push((held, kind, false));
                        let else_valid = self.expression(*else_, Some(id));
                        self.proven_kinds.pop();
                        else_valid?;
                    }
                    None => {
                        self.expression(*then_, Some(id))?;
                        self.expression(*else_, Some(id))?;
                    }
                }
            }
            TypedExprKind::NullishCoalesce { lhs, rhs } => {
                self.converted_into(&expression.ty, [*lhs, *rhs])?;
                self.expression(*lhs, Some(id))?;
                self.expression(*rhs, Some(id))?;
            }
            TypedExprKind::NonNullAssert { value } => self.expression(*value, Some(id))?,
            TypedExprKind::TypeofTag { value, .. } => {
                if expression.ty != Type::Boolean {
                    return Err(invalid("a `typeof` test is no boolean"));
                }
                self.expression(*value, Some(id))?;
            }
            // A value after an effect: of its own type (the comma's right
            // operand, `void`'s `undefined`, a call after its receiver,
            // INT-020; an element's index by a key that names a number,
            // INT-019), or the `false` of a `typeof` test that no value
            // passes, after the operand.
            TypedExprKind::EffectThen { effect, result } => {
                let value = self.typed_ast.try_expr(*result).map_err(arena)?;
                let typeof_false = matches!(value.kind, TypedExprKind::Boolean(false))
                    && expression.ty == Type::Boolean;
                if expression.ty != value.ty && !typeof_false {
                    return Err(invalid(
                        "a value after an effect is not of its type, and no `false` of a `typeof` test",
                    ));
                }
                self.expression(*effect, Some(id))?;
                self.expression(*result, Some(id))?;
            }
            TypedExprKind::Narrowed {
                path,
                source,
                binding,
                cast_info,
                inner,
            } => {
                let read = self.typed_ast.try_expr(*source).map_err(arena)?;
                // The narrowed read of an optional chain's held value
                // (`chains`, INT-062): in the branch its test proved it
                // present, at its type without its `null`, `undefined` and
                // `void`.
                if let TypedExprKind::LocalRef { ident, .. } = &read.kind
                    && is_role(&ident.name, super::chains::CHAIN_TEMPORARY)
                    && (!self.present_chains.contains(&ident.name.as_str())
                        || !(is_present_view(&read.ty, &expression.ty)
                            || self.is_present_view_by_aliases(&read.ty, &expression.ty)))
                {
                    return Err(invalid(
                        "a narrowed read that is no view of a chain's held value",
                    ));
                }
                let is_placeholder = self.with_errors && read.ty == Type::Error;
                if !is_placeholder && !self.reads_path(*source, path)? {
                    return Err(invalid(
                        "a narrowed read's path is not the reference its source reads",
                    ));
                }
                if read.ty == expression.ty
                    || *cast_info != cast_info_for(read.ty.clone(), expression.ty.clone())
                {
                    return Err(invalid(
                        "a narrowed read's cast is not from its source's type to its own",
                    ));
                }
                if !binding.name.starts_with("#narrow_")
                    || !self.narrow_bindings.insert(binding.name.as_str())
                {
                    return Err(invalid("a narrowed read's binding is not its own"));
                }
                let narrowed = self.typed_ast.try_expr(*inner).map_err(arena)?;
                if !matches!(
                    &narrowed.kind,
                    TypedExprKind::LocalNarrowRef { binding: read, path: read_path }
                        if read == binding && read_path == path
                ) || narrowed.ty != expression.ty
                {
                    return Err(invalid(
                        "a narrowed read does not read its own binding at its own type",
                    ));
                }
                self.expression(*source, Some(id))?;
                self.expression_at(*inner, Some(id), Place::NarrowedRead)?;
            }
            TypedExprKind::LocalNarrowRef { .. } => {
                if place != Place::NarrowedRead {
                    return Err(invalid("a narrowed binding's read outside its narrowing"));
                }
            }
            // `this` of a class's member, of the class's type (`classes`).
            TypedExprKind::This => {
                if self.this_class.as_ref() != Some(&expression.ty) {
                    return Err(invalid(
                        "a `this` outside a class's member or not of the class's type",
                    ));
                }
            }
            // `super(…)` in a constructor's body, of the class's base, a
            // `void` (`inheritance`, INT-063).
            TypedExprKind::SuperCtorCall { parent, args } => {
                let base = self
                    .this_declaration
                    .and_then(|class| class.extends.as_ref());
                if !self.in_constructor || base.map(|extends| &extends.parent) != Some(parent) {
                    return Err(invalid(
                        "a `super(…)` outside a constructor or not of its class's base",
                    ));
                }
                if expression.ty != Type::Void {
                    return Err(invalid("a `super(…)` that is not of the type `void`"));
                }
                let constructor = submilli_front_end::mangle::extend(parent, "constructor");
                let arities = self.external_function(&constructor)?;
                let passed = Passed {
                    type_arguments: 0,
                    predicate: false,
                    generic_defaults: &[],
                };
                self.external_arguments(id, arities, passed, args.iter().copied())?;
            }
            // `super.m(…)` in a member of a class, of a method a class it
            // extends declares (`inheritance`).
            TypedExprKind::SuperMethodCall {
                owner,
                name,
                args,
                type_args,
            } => {
                let in_member = self
                    .this_declaration
                    .is_some_and(|class| self.is_ancestor(&class.mangled_name, owner));
                if !in_member {
                    return Err(invalid(
                        "a `super.m(…)` outside a class's member or of no base of its class",
                    ));
                }
                // Of a base of the global scope that declares no such
                // method, its prototype's `toString` alone (CD-021 (c)),
                // of the prelude's `Error` or a class extending it
                // (`inheritance`'s `error_base`); of a class that
                // declares the method (`Map`'s `set`, INT-071; a
                // package's class's, INT-007), the method, which `method`
                // finds among the externals.
                if self.externals.prototype_to_strings.contains(owner)
                    && name.name == "toString"
                    && (!args.is_empty() || expression.ty != Type::String)
                {
                    return Err(invalid(
                        "a `super.toString(…)` of a base of the global scope that is no `toString()`",
                    ));
                }
                // An abstract method defines nothing a `super` call runs
                // (the pin's TS2513, which the lowering refuses, CD-030).
                if self.class_declarations.get(owner).is_some_and(|class| {
                    class
                        .methods
                        .iter()
                        .any(|method| method.abstract_member && method.name.name == name.name)
                }) {
                    return Err(invalid("a `super.m(…)` of an abstract method"));
                }
                // (A method with type parameters of its own takes the
                // call's type arguments, CD-026.)
                for type_arg in type_args {
                    self.type_parameters_in_scope(type_arg)?;
                }
                let arities = self.method(owner, &Member::Named(name.clone()))?;
                let passed = Passed {
                    type_arguments: type_args.len(),
                    predicate: false,
                    generic_defaults: &[],
                };
                self.external_arguments(id, arities, passed, args.iter().copied())?;
            }
            // `super.x` of a base's accessor, its getter called
            // (`inheritance`, CD-021).
            TypedExprKind::SuperGet { owner, name } => {
                self.super_accessor(owner, &name.name, true)?;
            }
            // A class of the global scope read as a value (`classes`'
            // `lower_class_value`, INT-071): a class of the prelude the
            // lowering read so, an `unknown` (the contract has no type of
            // a class's constructor); a class of the tree read so is row
            // `class-values`', which the lowering refuses.
            TypedExprKind::ClassValue { class } => {
                // (A class of the tree is read so by the brand check of its
                // private static alone, `#s in o`: `private_names`.)
                if !self.externals.class_values.contains(class)
                    || !(submilli_front_end::mangle::is_prelude_symbol(class)
                        || self.class_declarations.contains_key(class))
                {
                    return Err(invalid(
                        "a class read as a value that is no class of the global scope or of the tree the lowering read",
                    ));
                }
                if expression.ty != Type::Unknown {
                    return Err(invalid(
                        "a class read as a value that is not of the type `unknown`",
                    ));
                }
            }
            // Whether a private static field of the tree is defined, a
            // `boolean` (`private_names`' `private_static_test`): one that no
            // class of the tree declares would read as defined, or fail in
            // codegen.
            TypedExprKind::PrivateStaticDefined { mangled } => {
                if !self.private_statics.contains(mangled) {
                    return Err(invalid(
                        "a test of a private static that no class of the tree declares",
                    ));
                }
                if expression.ty != Type::Boolean {
                    return Err(invalid(
                        "a test of a private static that is not of the type `boolean`",
                    ));
                }
            }
            // `x instanceof C` of a class of the tree or of the global
            // scope, a `boolean` (`classes`); `x instanceof Uint8Array`, of
            // the prelude's byte arrays, which upstream tests as its own
            // type (SUB-663).
            TypedExprKind::InstanceOf { value, class } => {
                if expression.ty != Type::Boolean {
                    return Err(invalid("an `instanceof` that is not of the type `boolean`"));
                }
                match class {
                    Type::Uint8Array => {}
                    Type::ClassRef { mangled, .. } => {
                        self.type_parameters_in_scope(class)?;
                        if !self.class_properties.contains_key(mangled)
                            && !self.externals.classes.contains(mangled)
                        {
                            return Err(invalid(
                                "an `instanceof` of a class neither of the tree nor read",
                            ));
                        }
                    }
                    _ => return Err(invalid("an `instanceof` of no class")),
                }
                self.expression(*value, Some(id))?;
            }
            _ => {
                return Err(invalid(
                    "an expression of a kind the lowering does not produce",
                ));
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// Whether each of `values`, held at `slot`, holds a generic function
    /// type nowhere `slot` holds a plain function type, nor one of other
    /// type parameters by position (`held_generics`): a value of one
    /// reaches a plain slot only through an `InstantiateFunction`
    /// (INT-038), else a call reaches it with no type arguments; and inside
    /// another type only where the slot holds its type parameters too
    /// (INT-049, row `generic-value-conversions`' G1 and G2).
    fn converted_into(
        &self,
        slot: &Type,
        values: impl IntoIterator<Item = ExprId>,
    ) -> Result<(), CompilerFailure> {
        for value in values {
            let held = &self.typed_ast.try_expr(value).map_err(arena)?.ty;
            // (A walk past its budget is a pair the lowering refused where
            // it checks a flow, `generic_values`: accepted here.)
            if let HeldGenerics::Unconverted(defect) = held_generics(held, slot) {
                return Err(invalid(defect));
            }
        }
        Ok(())
    }

    /// The structural type `ty` (an object, an array, a tuple, a union)
    /// has its shape among the tree's: the back end's representation of
    /// its values.
    fn shaped(&self, ty: &Type, defect: &str) -> Result<(), CompilerFailure> {
        match Shape::from_type(ty) {
            Some(shape) if !self.shapes.contains(&shape) => Err(invalid(defect)),
            _ => Ok(()),
        }
    }

    /// Whether `last`, a call's last argument, is the rest parameter's
    /// value the lowering made of the call's written arguments `authored`:
    /// an array or a tuple literal it packed (no written argument), or the
    /// elements of the array of a call's arguments bound by position
    /// (`spreads`).
    fn is_packed_rest(
        &self,
        last: ExprId,
        authored: Option<&Vec<TypedArrayElement>>,
    ) -> Result<bool, CompilerFailure> {
        Ok(match &self.typed_ast.try_expr(last).map_err(arena)?.kind {
            TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. } => {
                authored.is_some_and(|authored| !authored.iter().any(|arg| arg.expr_id() == last))
            }
            TypedExprKind::MethodCall { receiver, .. } => {
                self.typed_ast.tuple_call_spread_sources.contains(receiver)
            }
            // A packed tuple viewed as the rest's union (I-250, D-479).
            TypedExprKind::Cast { value, .. } if self.externals.packed_views.contains(value) => {
                self.is_packed_rest(*value, authored)?
            }
            _ => false,
        })
    }

    /// The array `source` of the arguments of the call `call`, which
    /// `user` (a read of a position, or of the rest parameter's elements)
    /// reads (`spreads`): an array of `unknown` elements the tree lists as
    /// evaluated once (`tuple_call_spread_sources`), walked at its first
    /// read, which the back end evaluates it at, and read by no other
    /// call.
    fn spread_source(
        &mut self,
        source: ExprId,
        user: ExprId,
        call: Option<ExprId>,
    ) -> Result<(), CompilerFailure> {
        // A read of a position, or the rest's tail, is an argument of the
        // call whose arguments the array holds (the tail, or its view as
        // the rest's union, I-409, D-485): the back end holds the array
        // until that call ends.
        // (A defence beside the owner's check below: a view the lowering
        // makes is its call's argument, and a tail read by its own call
        // follows that call's reads of positions.)
        let viewed = call.and_then(|view| {
            let outer = self.packed_view_parents.get(&view).copied().flatten()?;
            self.is_argument_of(view, outer).then_some((outer, view))
        });
        let Some((call, argument)) = call
            .filter(|call| self.is_argument_of(user, *call))
            .map(|call| (call, user))
            .or(viewed)
        else {
            return Err(invalid("a read of a call's arguments is in no call"));
        };
        if !self.typed_ast.tuple_call_spread_sources.contains(&source) {
            return Err(invalid(
                "a read of a call's arguments reads no array of them",
            ));
        }
        match self.spread_sources.get(&source) {
            Some(owner) if *owner == call => {
                if source.0 >= user.0 {
                    return Err(invalid("an expression does not come before its parent"));
                }
                return Ok(());
            }
            Some(_) => return Err(invalid("a call's arguments are read by another call")),
            None => {}
        }
        // The first user is a read of a position: a tail follows the fixed
        // parameters' reads, or, of a callee of no fixed parameter, is the
        // call's only argument (`f(...e, ...xs)` of a rest of a type
        // parameter's type, I-250, D-479).
        // (Or the choice of one and its default, `spread_choice`.)
        let first_read = matches!(
            self.typed_ast.try_expr(user).map_err(arena)?.kind,
            TypedExprKind::IndexAccess { .. } | TypedExprKind::Ternary { .. }
        );
        if !first_read && self.sole_argument_of(call) != Some(argument) {
            return Err(invalid(
                "a call's rest arguments are read before its fixed ones",
            ));
        }
        let array = self.typed_ast.try_expr(source).map_err(arena)?;
        let collected = matches!(&array.kind, TypedExprKind::ArrayLiteral { element_ty, .. }
            if *element_ty == Type::Unknown)
            && array.ty == Type::Array(Box::new(Type::Unknown));
        if !collected {
            return Err(invalid(
                "a call's arguments are no array of `unknown` elements",
            ));
        }
        self.spread_sources.insert(source, call);
        self.expression(source, Some(user))
    }

    /// The argument of `call`, a call of one argument.
    fn sole_argument_of(&self, call: ExprId) -> Option<ExprId> {
        match &self.typed_ast.try_expr(call).ok()?.kind {
            TypedExprKind::Call { args, .. }
            | TypedExprKind::CallClosure { args, .. }
            | TypedExprKind::MethodCall { args, .. }
            | TypedExprKind::IntrinsicCall { args, .. }
            | TypedExprKind::SuperCtorCall { args, .. }
            | TypedExprKind::SuperMethodCall { args, .. }
            | TypedExprKind::VirtualCall { args, .. } => match args.as_slice() {
                [only] => Some(*only),
                _ => None,
            },
            TypedExprKind::GenericCall { args, .. }
            | TypedExprKind::GenericMethodCall { args, .. } => match args.as_slice() {
                [only] => Some(only.expr),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether `argument` is one of the arguments of `call`, a call.
    fn is_argument_of(&self, argument: ExprId, call: ExprId) -> bool {
        let Ok(call) = self.typed_ast.try_expr(call) else {
            return false;
        };
        match &call.kind {
            TypedExprKind::Call { args, .. }
            | TypedExprKind::CallClosure { args, .. }
            | TypedExprKind::MethodCall { args, .. }
            | TypedExprKind::IntrinsicCall { args, .. }
            | TypedExprKind::SuperCtorCall { args, .. }
            | TypedExprKind::SuperMethodCall { args, .. }
            | TypedExprKind::VirtualCall { args, .. } => args.contains(&argument),
            TypedExprKind::GenericCall { args, .. }
            | TypedExprKind::GenericMethodCall { args, .. } => {
                args.iter().any(|arg| arg.expr == argument)
            }
            _ => false,
        }
    }

    /// The index `index` of `user`, a read of a call's arguments by
    /// position: a whole number, the position.
    fn spread_position(&mut self, index: ExprId, user: ExprId) -> Result<(), CompilerFailure> {
        let position = self.node(index, Some(user))?;
        let whole = matches!(position.kind, TypedExprKind::Number(number)
            if number >= 0.0 && number.fract() == 0.0)
            && position.ty == Type::Number;
        if whole {
            Ok(())
        } else {
            Err(invalid("a read of a call's arguments is at no position"))
        }
    }

    /// The test `cond` and the read `read` of `choice`, an argument of
    /// `call` (`spreads`, INT-155): `position < arguments.length` and the
    /// read of that position of the same array, which the test evaluates.
    fn spread_choice(
        &mut self,
        choice: ExprId,
        call: Option<ExprId>,
        cond: ExprId,
        read: ExprId,
    ) -> Result<(), CompilerFailure> {
        let defect = "a choice of a call's argument tests no length of its arguments";
        let TypedExprKind::IndexAccess { receiver, index } = &self.node(read, Some(choice))?.kind
        else {
            return Err(invalid(defect));
        };
        self.spread_source(*receiver, choice, call)?;
        self.spread_position(*index, read)?;
        self.spread_reads.insert(read);
        let test = self.node(cond, Some(choice))?;
        let TypedExprKind::Binary {
            op: BinOp::Lt,
            lhs,
            rhs,
        } = &test.kind
        else {
            return Err(invalid(defect));
        };
        self.spread_position(*lhs, cond)?;
        let length = self.node(*rhs, Some(cond))?;
        let TypedExprKind::InterfacePropertyAccess {
            receiver: measured,
            iface,
            name,
        } = &length.kind
        else {
            return Err(invalid(defect));
        };
        self.property(iface, &name.name)?;
        let position = |id: ExprId| match self.typed_ast.try_expr(id).map(|at| &at.kind) {
            Ok(TypedExprKind::Number(position)) => Some(*position),
            _ => None,
        };
        if test.ty != Type::Boolean
            || length.ty != Type::Number
            || measured != receiver
            || name.name != "length"
            || position(*lhs) != position(*index)
        {
            return Err(invalid(defect));
        }
        Ok(())
    }

    /// The statics read or called through a subclass
    /// (`inherited_static_receivers`, `inheritance`, INT-063): each a read
    /// of a static field's global or a call of a static method's function
    /// of the tree, of a class the listed class of the tree extends, or the
    /// value of a built-in's constructor that it extends (`host_statics`).
    fn static_receiver_table(&self) -> Result<(), CompilerFailure> {
        for (id, subclass) in &self.typed_ast.inherited_static_receivers {
            let reached = usize::try_from(id.0)
                .ok()
                .and_then(|index| self.seen_exprs.get(index))
                == Some(&true);
            let expression = self.typed_ast.try_expr(*id).map_err(arena)?;
            let Some(mangled) = super::script::static_use(&expression.kind) else {
                return Err(invalid(
                    "a static's receiver lists no static's read or call",
                ));
            };
            if !reached || !self.class_properties.contains_key(subclass) {
                return Err(invalid(
                    "a static's receiver lists no expression or no class of the tree",
                ));
            }
            if !self.inherits_static(subclass, &mangled) {
                return Err(invalid(
                    "a static's receiver is no class that inherits the static",
                ));
            }
        }
        Ok(())
    }

    /// Whether `mangled` names a static of a class that `subclass`
    /// extends: of the tree's chain, or past it, of the global scope's
    /// chain the lowering noted; or a built-in class's constructor's value,
    /// or a method of the interface it is declared at (`host_statics`).
    fn inherits_static(&self, subclass: &MangledName, mangled: &MangledName) -> bool {
        let owner_of = |class: &MangledName| {
            let prefix = submilli_front_end::mangle::static_member(class, "");
            mangled.as_str().starts_with(prefix.as_str())
        };
        let mut next = self.parent_of(subclass);
        let mut steps = 0usize;
        while let Some(class) = next {
            let is_constructors = |interface: &MangledName| {
                let method = submilli_front_end::mangle::extend(interface, "");
                class == mangled || mangled.as_str().starts_with(method.as_str())
            };
            let interface = self.externals.constructor_interfaces.get(class);
            if owner_of(class) || interface.is_some_and(is_constructors) {
                return true;
            }
            if steps > self.chain_bound() {
                return false;
            }
            steps = steps.saturating_add(1);
            next = self.parent_of(class);
        }
        false
    }

    /// The class `class` extends: of the tree, or past it, of the global
    /// scope (as the lowering noted its chain).
    fn parent_of(&self, class: &MangledName) -> Option<&'t MangledName> {
        self.class_parents
            .get(class)
            .copied()
            .or_else(|| self.externals.class_parents.get(class))
    }

    /// The most steps a chain of classes takes.
    fn chain_bound(&self) -> usize {
        self.class_parents
            .len()
            .saturating_add(self.externals.class_parents.len())
    }

    /// Each node the spread tables list is a node of the tree in its role
    /// (`spreads`): an array of a call's arguments read by its call, a read
    /// of it, a source spread into a rest parameter's array.
    fn spread_tables(&self) -> Result<(), CompilerFailure> {
        let reached = |id: &ExprId| {
            usize::try_from(id.0)
                .ok()
                .and_then(|index| self.seen_exprs.get(index))
                == Some(&true)
        };
        if !self.typed_ast.tuple_call_spread_sources.iter().all(reached)
            || !self.typed_ast.call_spread_index_reads.iter().all(reached)
        {
            return Err(invalid("a spread table lists no expression of the tree"));
        }
        // A listed array is one a call reads its arguments from, a listed
        // read one of its positions.
        if !self
            .typed_ast
            .tuple_call_spread_sources
            .iter()
            .all(|source| self.spread_sources.contains_key(source))
            || !self
                .typed_ast
                .call_spread_index_reads
                .iter()
                .all(|read| self.spread_reads.contains(read))
        {
            return Err(invalid(
                "a spread table lists an expression of the tree in no role of its own",
            ));
        }
        if self
            .typed_ast
            .call_spread_values
            .iter()
            .any(|source| !self.spread_values.contains(source))
        {
            return Err(invalid(
                "a spread table lists no source of a rest parameter's array",
            ));
        }
        Ok(())
    }

    /// The arguments `args` of the call `call` of a function of the tree
    /// or of a function value, which takes `params`.
    fn arguments(
        &mut self,
        call: ExprId,
        params: usize,
        args: impl ExactSizeIterator<Item = ExprId>,
    ) -> Result<(), CompilerFailure> {
        if params != args.len() {
            return Err(invalid("a call's arguments do not match its parameters"));
        }
        if args.len() == 0 {
            return self.discarded_arguments(call);
        }
        for arg in args {
            self.expression(arg, Some(call))?;
        }
        Ok(())
    }

    /// The written arguments of the call `call` that passes none, which the
    /// back end evaluates from the call's `authored_arguments` after its
    /// callee (`spreads`: an empty tuple's spread to a callee of no
    /// parameter, upstream's `emit_discarded_call_arguments`), each a child
    /// of the call. A dispatched call's groups share its span, and the
    /// authored list one keeps is reads of the held arguments (INT-030),
    /// the children of that group's call: a group of no argument walks
    /// none of them (their reads have no effect).
    fn discarded_arguments(&mut self, call: ExprId) -> Result<(), CompilerFailure> {
        let span = self.typed_ast.try_expr(call).map_err(arena)?.span;
        let Some(authored) =
            self.typed_ast
                .authored_arguments
                .get(&(span.file.0, span.start, span.end))
        else {
            return Ok(());
        };
        let mut held = true;
        for element in authored {
            let expression = self.typed_ast.try_expr(element.expr_id()).map_err(arena)?;
            held &= matches!(&expression.kind, TypedExprKind::LocalRef { ident, .. }
                if is_held_argument(&ident.name));
        }
        if held {
            return Ok(());
        }
        for element in authored {
            self.expression(element.expr_id(), Some(call))?;
        }
        Ok(())
    }

    /// The arguments `args` of the call `call` of a generic function of
    /// the tree that takes `params`, the last a rest parameter of the slot
    /// `rest`, which names the function's type parameters: its packed
    /// array is of the declared elements (upstream's `pack_rest_tail` of a
    /// generic call: the back end boxes them as the callee's slot holds
    /// them), so only its type names type parameters out of the caller's
    /// scope; the elements are the caller's.
    fn generic_arguments(
        &mut self,
        call: ExprId,
        params: usize,
        args: &[ExprId],
        rest: &'t Type,
    ) -> Result<(), CompilerFailure> {
        let Some((packed, fixed)) = args.split_last() else {
            return Err(invalid("a call's arguments do not match its parameters"));
        };
        if params != args.len() {
            return Err(invalid("a call's arguments do not match its parameters"));
        }
        for arg in fixed {
            self.expression(*arg, Some(call))?;
        }
        let packed = *packed;
        let array = self.typed_ast.try_expr(packed).map_err(arena)?;
        // The rest parameter's elements of the array of a call's arguments
        // bound by position (`spreads`), of the caller's type of the rest
        // slot (upstream's `collect_call_arguments` of a generic call).
        if let TypedExprKind::MethodCall { receiver, .. } = &array.kind
            && self.typed_ast.tuple_call_spread_sources.contains(receiver)
        {
            return self.expression(packed, Some(call));
        }
        // (The tail viewed as the caller's union of the rest slot, where
        // the arguments after a spread at a fixed position are of no one
        // member, I-409, D-485: as the tail itself is the caller's type of
        // the slot, its view's target is the instance's union, which the
        // `Cast` arm holds to the form of a packed view, as a plain call's;
        // TypeScript's assignability proves it, D-479.)
        if let TypedExprKind::Cast { value, .. } = &array.kind
            && self.externals.packed_views.contains(value)
            && let TypedExprKind::MethodCall { receiver, .. } =
                &self.typed_ast.try_expr(*value).map_err(arena)?.kind
            && self.typed_ast.tuple_call_spread_sources.contains(receiver)
        {
            return self.expression(packed, Some(call));
        }
        // A rest slot of a type parameter's type (`...xs: T`, INT-050)
        // takes the array or the tuple of the type the call instantiates
        // it with, the caller's, which the back end boxes as it boxes any
        // argument of that slot.
        // (So does one of a union of such a type and others, `...rest: A |
        // [number]`, whose arguments are of no other member.)
        let of_generic_member = matches!(rest.peel(), Type::Union(members)
            if members.iter().any(super::calls::is_generic_rest))
            && matches!(
                array.kind,
                TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. }
            )
            && !packing_slots(rest)
                .into_iter()
                .filter(|slot| !super::calls::is_generic_rest(slot))
                .any(|slot| match (slot, &array.ty) {
                    (Type::Tuple(declared), Type::Tuple(written)) => {
                        fills_declared_tuple(declared, &written.elements)
                    }
                    (slot, written) => slot == written,
                });
        if super::calls::is_generic_rest(rest) || of_generic_member {
            // (Viewed as the union of tuples the call instantiates it with
            // where the arguments are of no one member, I-591: a view the
            // `Cast` arm holds to its form, as a plain call's.)
            let packs = match &array.kind {
                TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. } => true,
                TypedExprKind::Cast { value, .. } => self.externals.packed_views.contains(value),
                _ => false,
            };
            if !packs {
                return Err(invalid("a generic call's rest argument is no packed array"));
            }
            return self.expression(packed, Some(call));
        }
        if packed.0 >= call.0 {
            return Err(invalid("an expression does not come before its parent"));
        }
        once(&mut self.seen_exprs, packed.0)?;
        // A tuple of the declared slots viewed as the declared union, where
        // the arguments are of no one member (I-408, D-485): with no check,
        // to the rest's own type, of a packed tuple of no more elements
        // than a member takes, a level below.
        let (packed, array) = match &array.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } if self.externals.packed_views.contains(value) => {
                let viewed = self.typed_ast.try_expr(*value).map_err(arena)?;
                // (No more elements than a member takes, nor fewer than it
                // requires.)
                let fits = match &viewed.ty {
                    Type::Tuple(tuple) => packing_slots(rest).iter().any(|slot| {
                        matches!(slot, Type::Tuple(member)
                            if tuple.elements.len() >= member.required_len()
                                && (member.is_variadic()
                                    || tuple.elements.len() <= member.elements.len()))
                    }),
                    _ => true,
                };
                // (Beside errors, of no member: `T["a"] | []`, no array.)
                let fits = fits || self.with_errors;
                if check.is_some()
                    || !matches!(rest.peel(), Type::Union(_))
                    || target_ty.peel() != rest.peel()
                    || array.ty != *target_ty
                    || !fits
                    || !is_packed_view(self.typed_ast, viewed)
                {
                    return Err(invalid("a cast that is no view of a packed rest tuple"));
                }
                if value.0 >= packed.0 {
                    return Err(invalid("an expression does not come before its parent"));
                }
                once(&mut self.seen_exprs, value.0)?;
                return self.generic_viewed_arguments(*value, viewed, rest);
            }
            _ => (packed, array),
        };
        // The array of the declared elements (through an alias or
        // `readonly`, which name the array), with the sources spread into
        // it the tree lists; or, of a tuple's rest slot, the tuple of the
        // written ones, of its positions' types, or the array of `unknown`
        // elements with a spread, of the slot's type (INT-044).
        let spread_listed = |elements: &[TypedArrayElement]| {
            elements.iter().all(|element| match element {
                TypedArrayElement::Spread(source) => {
                    self.typed_ast.call_spread_values.contains(source)
                }
                TypedArrayElement::Value(_) => true,
            })
        };
        // (Of a slot of a union or an intersection, the array of a member
        // or of its array's or tuple's part, I-250, D-479.)
        let packed_slot = |slot: &Type| -> Option<Vec<ExprId>> {
            match (&array.kind, slot) {
                (
                    TypedExprKind::ArrayLiteral {
                        elements,
                        element_ty,
                    },
                    Type::Array(declared),
                ) if array.ty == *slot && **declared == *element_ty && spread_listed(elements) => {
                    Some(elements.iter().map(TypedArrayElement::expr_id).collect())
                }
                (
                    TypedExprKind::ArrayLiteral {
                        elements,
                        element_ty,
                    },
                    Type::Tuple(_),
                ) if array.ty == *slot
                    && *element_ty == Type::Unknown
                    && elements
                        .iter()
                        .any(|element| matches!(element, TypedArrayElement::Spread(_)))
                    && spread_listed(elements) =>
                {
                    Some(elements.iter().map(TypedArrayElement::expr_id).collect())
                }
                (
                    TypedExprKind::TupleLiteral {
                        elements,
                        element_types,
                    },
                    Type::Tuple(declared),
                ) if matches!(&array.ty, Type::Tuple(written) if written.elements == *element_types && written.optional == 0 && written.variadic.is_none())
                    && fills_declared_tuple(declared, element_types) =>
                {
                    Some(elements.clone())
                }
                _ => None,
            }
        };
        if !matches!(
            array.kind,
            TypedExprKind::ArrayLiteral { .. } | TypedExprKind::TupleLiteral { .. }
        ) {
            return Err(invalid("a generic call's rest argument is no packed array"));
        }
        let Some(elements) = packing_slots(rest).into_iter().find_map(packed_slot) else {
            return Err(invalid(
                "a generic call's rest argument is no array of its callee's declared elements",
            ));
        };
        if !self
            .typed_ast
            .runtime_type_tests
            .contains_key(array.ty.peel())
        {
            return Err(invalid("an expression's type has no runtime test"));
        }
        if let TypedExprKind::ArrayLiteral {
            elements: written, ..
        } = &array.kind
        {
            for element in written {
                if let TypedArrayElement::Spread(source) = element {
                    self.spread_values.insert(*source);
                }
            }
        }
        // (Its shape is its callee's rest slot's, which the function's own
        // declaration holds.)
        for element in elements {
            self.expression(element, Some(packed))?;
        }
        Ok(())
    }

    /// The packed tuple `packed` (`viewed`) of a generic call's arguments
    /// viewed as its rest's union `rest` (I-408, I-409, D-485): a tuple
    /// literal of its written arguments, each of its declared slot at its
    /// position ([`is_declared_slot`]), or an array literal of `unknown`
    /// elements with spreads the tree lists, of such a tuple's type or of
    /// `unknown[]` (a copy); each element the caller's.
    fn generic_viewed_arguments(
        &mut self,
        packed: ExprId,
        viewed: &'t submilli_front_end::typed_ast::TypedExpr,
        rest: &Type,
    ) -> Result<(), CompilerFailure> {
        let with_errors = self.with_errors;
        let declared_slots = |tuple: &submilli_front_end::types::TupleType| {
            // (Beside errors, slots of no member: `T["a"] | []` at a `T` that
            // is not its constraint.)
            with_errors
                || tuple.optional == 0
                    && tuple
                        .elements
                        .iter()
                        .enumerate()
                        .all(|(position, element)| is_declared_slot(rest, position, element))
        };
        let unknown_array = Type::Array(Box::new(Type::Unknown));
        let elements: Vec<ExprId> = match &viewed.kind {
            TypedExprKind::TupleLiteral {
                elements,
                element_types,
            } if matches!(&viewed.ty, Type::Tuple(tuple)
                if tuple.elements == *element_types && declared_slots(tuple))
                && elements.len() == element_types.len() =>
            {
                elements.clone()
            }
            TypedExprKind::ArrayLiteral {
                elements,
                element_ty,
            } if *element_ty == Type::Unknown
                && (viewed.ty == unknown_array
                    || matches!(&viewed.ty, Type::Tuple(tuple) if declared_slots(tuple)))
                && elements
                    .iter()
                    .any(|element| matches!(element, TypedArrayElement::Spread(_))) =>
            {
                for element in elements {
                    if let TypedArrayElement::Spread(source) = element {
                        if !self.typed_ast.call_spread_values.contains(source) {
                            return Err(invalid("a packed rest argument holds a spread"));
                        }
                        self.spread_values.insert(*source);
                    }
                }
                elements.iter().map(TypedArrayElement::expr_id).collect()
            }
            _ => return Err(invalid("a cast that is no view of a packed rest tuple")),
        };
        if !self
            .typed_ast
            .runtime_type_tests
            .contains_key(viewed.ty.peel())
        {
            return Err(invalid("an expression's type has no runtime test"));
        }
        for element in elements {
            self.expression(element, Some(packed))?;
        }
        Ok(())
    }

    /// The arguments `args` of the call `call` into the global scope, of a
    /// function or method that takes one of `arities`: one argument per
    /// parameter, the last one the packed rest arguments exactly where the
    /// callee packs them.
    fn external_arguments(
        &mut self,
        call: ExprId,
        arities: &BTreeSet<Arity>,
        passed: Passed<'t>,
        args: impl ExactSizeIterator<Item = ExprId> + Clone,
    ) -> Result<(), CompilerFailure> {
        let count = args.len();
        // The packed rest arguments are an array literal the lowering made:
        // no argument the call's author wrote (an array literal of the
        // script's is one since INT-019), which the tree keeps by the
        // call's span whenever it packs or splices.
        let span = self.typed_ast.try_expr(call).map_err(arena)?.span;
        let authored = self
            .typed_ast
            .authored_arguments
            .get(&(span.file.0, span.start, span.end));
        let packed = match args.clone().last() {
            Some(last) => self.is_packed_rest(last, authored)?,
            None => false,
        };
        let mut taking = arities
            .iter()
            .filter(|arity| arity.params == count)
            .peekable();
        if taking.peek().is_none() {
            return Err(invalid("a call's arguments do not match its parameters"));
        }
        // A callee that packs takes the array last; one whose last
        // parameter defaults to `[]` takes the array a call that leaves it
        // out splices (INT-037).
        let left_out = authored.is_some_and(|authored| authored.len() < count);
        let spliced = packed && left_out;
        let mut packing = taking
            .filter(|arity| arity.packs_rest == packed || (spliced && arity.defaults_to_array))
            .peekable();
        if packing.peek().is_none() {
            return Err(invalid(if packed {
                "an array literal is no packed rest argument of a call"
            } else {
                "a call does not pack its rest arguments"
            }));
        }
        // (A spliced `[]` at the place of a packed rest argument holds no
        // spread, which is all that place adds.)
        // The type arguments and the predicate are the callee's: a generic
        // function's call passes one type argument per type parameter, a
        // method's its own where the callee takes them, and a call has a
        // predicate exactly where its callee is a type guard or an
        // assertion.
        let mut typed = packing
            .filter(|arity| arity.type_arguments == passed.type_arguments)
            .peekable();
        if typed.peek().is_none() {
            return Err(invalid(
                "a call's type arguments do not match its callee's type parameters",
            ));
        }
        // (Of a function with two bodies, TypeScript's TS2393, the call may
        // be of the one and the declaration the other's.)
        if !typed.any(|arity| arity.predicate == passed.predicate) && !self.with_errors {
            return Err(invalid(if passed.predicate {
                "a call has a type predicate its callee has not"
            } else {
                "a call of a type guard or an assertion has no type predicate"
            }));
        }
        if count == 0 {
            return self.discarded_arguments(call);
        }
        let last = count.saturating_sub(1);
        let written = authored.map_or(count, Vec::len);
        for (index, arg) in args.enumerate() {
            // A generic callee's spliced default of a slot that names its
            // type parameters (`xs: T[] = []`) is of that declared slot
            // (INT-050).
            if passed.type_arguments > 0 && index >= written && self.is_generic_default(arg)? {
                let slot = passed.generic_defaults.get(index).and_then(Option::as_ref);
                self.generic_default(arg, call, slot)?;
                continue;
            }
            let place = if packed && index == last {
                Place::RestArgument
            } else {
                Place::Argument
            };
            self.expression_at(arg, Some(call), place)?;
        }
        Ok(())
    }

    /// Whether `arg`, an argument a generic call splices for a parameter
    /// it leaves out, is a default of a slot that names the callee's type
    /// parameters: an empty array literal (`[]`) whose type names a type
    /// parameter out of the caller's scope. (A spliced `{}` is of the
    /// empty object type, which names none.)
    fn is_generic_default(&self, arg: ExprId) -> Result<bool, CompilerFailure> {
        let expression = self.typed_ast.try_expr(arg).map_err(arena)?;
        let empty = matches!(
            &expression.kind,
            TypedExprKind::ArrayLiteral { elements, .. } if elements.is_empty()
        );
        let out_of_scope = submilli_front_end::type_size::free_type_vars(&expression.ty)
            .iter()
            .any(|name| !self.type_parameters.contains(name.as_str()));
        Ok(empty && out_of_scope)
    }

    /// The default `arg` of the call `call` ([`Self::is_generic_default`]):
    /// of the callee's declared slot, as upstream's `fill_omitted_defaults`
    /// writes it, which the back end holds as the callee's slot holds it:
    /// an array of its element type, of the callee's declared `slot` at its
    /// position, with a runtime test of its type, as any expression has.
    fn generic_default(
        &mut self,
        arg: ExprId,
        call: ExprId,
        slot: Option<&Type>,
    ) -> Result<(), CompilerFailure> {
        if arg.0 >= call.0 {
            return Err(invalid("an expression does not come before its parent"));
        }
        // A level of the tree, as any expression is (`node`), of a type
        // with its runtime test and its shape; only its type parameters are
        // the callee's.
        self.enter()?;
        once(&mut self.seen_exprs, arg.0)?;
        let expression = self.typed_ast.try_expr(arg).map_err(arena)?;
        let typed = matches!(
            (&expression.kind, &expression.ty),
            (TypedExprKind::ArrayLiteral { element_ty, .. }, Type::Array(element))
                if **element == *element_ty
        ) && slot == Some(&expression.ty);
        if !typed {
            return Err(invalid("a spliced default is not of its parameter's slot"));
        }
        if !self
            .typed_ast
            .runtime_type_tests
            .contains_key(expression.ty.peel())
        {
            return Err(invalid("an expression's type has no runtime test"));
        }
        self.shaped(&expression.ty, "an expression's type has no shape")?;
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// The block `id` of the statements `statements`, the body of a
    /// function or a closure of the parameters `params`, whose first
    /// `count` statements initialize them (`parameters`, INT-037): one an
    /// `AssignLocal` of each parameter in order, at its slot's type, of
    /// its argument's read, or, of a defaulted one, of `input ===
    /// undefined ? default : input` with the input cast to the slot less
    /// `undefined`, each of a pattern's parameter followed by the `let`s
    /// and `const`s that take it apart (INT-057); then the body's
    /// statements.
    fn prologue_block(
        &mut self,
        id: StmtId,
        statements: &'t [StmtId],
        params: &'t [TypedParam],
        count: usize,
    ) -> Result<(), CompilerFailure> {
        if !params.iter().any(initializes_in_prologue) {
            return Err(invalid(
                "a parameter prologue does not initialize its function's parameters",
            ));
        }
        let Some((prologue, body)) = statements.split_at_checked(count) else {
            return Err(invalid("a parameter prologue is longer than its block"));
        };
        let mut prologue = prologue.iter().copied().peekable();
        for param in params {
            let Some(statement) = prologue.next() else {
                return Err(invalid(
                    "a parameter prologue does not initialize its function's parameters",
                ));
            };
            self.prologue_statement(id, statement)?;
            let TypedStmtKind::AssignLocal {
                ident,
                target_ty,
                value,
                boxed: false,
                narrowed_shadow_ty: None,
            } = &self.typed_ast.try_stmt(statement).map_err(arena)?.kind
            else {
                return Err(invalid("a parameter's initialization is no assignment"));
            };
            if ident.name != param.name.name || *target_ty != param.ty {
                return Err(invalid(
                    "a parameter's initialization assigns another local or type",
                ));
            }
            self.enter()?;
            let initialized = self.initialization(*value, param);
            self.depth = self.depth.saturating_sub(1);
            initialized?;
            // A pattern's parameter (`patterns`, INT-057): the statements
            // that take its value apart, each a declaration of the
            // prologue's scope (a name, or a temporary), or an iterator's
            // step, a block or the rest's loop, which initializes nothing
            // (`pattern_steps`, INT-061), up to the next parameter's
            // initialization.
            if super::patterns::is_pattern_temporary(&param.name.name) {
                while let Some(next) = prologue.next_if(|next| {
                    self.typed_ast.try_stmt(*next).is_ok_and(|statement| {
                        matches!(
                            statement.kind,
                            TypedStmtKind::Let { .. } | TypedStmtKind::Const { .. }
                        )
                    }) || self.is_step(*next)
                }) {
                    let declares = self.typed_ast.try_stmt(next).is_ok_and(|statement| {
                        matches!(
                            statement.kind,
                            TypedStmtKind::Let { .. } | TypedStmtKind::Const { .. }
                        )
                    });
                    if self.typed_ast.parameter_initializations.contains(&next) != declares {
                        return Err(invalid(if declares {
                            "a parameter prologue's statement is no initialization"
                        } else {
                            "a parameter prologue's step is an initialization"
                        }));
                    }
                    if declares {
                        self.prologue_statements.insert(next);
                    }
                    self.statement(next, Some(id))?;
                }
            }
        }
        if prologue.next().is_some() {
            return Err(invalid(
                "a parameter prologue does not initialize its function's parameters",
            ));
        }
        body.iter()
            .try_for_each(|child| self.statement(*child, Some(id)))
    }

    /// Whether `statement` is a statement of a pattern's own that writes
    /// nothing of the program's, a dictionary rest's copy (a `for…of` of a
    /// pattern's temporary, `pattern_rests`) or an iterator's step of an
    /// array pattern (`pattern_steps`): a block, or the rest's `while`, of the step's
    /// result held in a pattern's temporary and its test, an `if` whose
    /// `else` holds one statement (the `push`) and whose `then` is empty
    /// (or, of the rest's loop, holds its `break`). (Its parts are walked
    /// as any statement's; this is its shape.)
    fn is_step(&self, statement: StmtId) -> bool {
        let kind = |id: StmtId| {
            self.typed_ast
                .try_stmt(id)
                .ok()
                .map(|statement| &statement.kind)
        };
        let block_of = |id: StmtId, stop: bool| {
            let Some(TypedStmtKind::Block(statements)) = kind(id) else {
                return false;
            };
            let [result, test] = statements.as_slice() else {
                return false;
            };
            let holds = matches!(
                kind(*result),
                Some(TypedStmtKind::Const { name, .. })
                    if super::patterns::is_pattern_temporary(&name.name)
            );
            let Some(TypedStmtKind::If {
                then_block,
                else_block: Some(else_block),
                ..
            }) = kind(*test)
            else {
                return false;
            };
            let then_ok = match kind(*then_block) {
                Some(TypedStmtKind::Block(inner)) if stop => {
                    matches!(inner.as_slice(), [only] if matches!(kind(*only), Some(TypedStmtKind::Break)))
                }
                Some(TypedStmtKind::Block(inner)) => inner.is_empty(),
                _ => false,
            };
            let pushes = matches!(
                kind(*else_block),
                Some(TypedStmtKind::Block(inner))
                    if matches!(inner.as_slice(), [only] if matches!(kind(*only), Some(TypedStmtKind::Expr(_))))
            );
            holds && then_ok && pushes
        };
        match kind(statement) {
            Some(TypedStmtKind::Block(_)) => block_of(statement, false),
            Some(TypedStmtKind::While { body, .. }) => block_of(*body, true),
            // A rest's copy (`pattern_rests`): a loop of a pattern's
            // temporary whose block skips the names left out, `if (…) {
            // continue }` each, and ends with the copy's store; its
            // `continue`s are its own, and no other jump leaves it.
            Some(TypedStmtKind::ForOf { name, body, .. }) => {
                let Some(TypedStmtKind::Block(statements)) = kind(*body) else {
                    return false;
                };
                let Some((store, skips)) = statements.split_last() else {
                    return false;
                };
                let skips_only = skips.iter().all(|skip| {
                    let Some(TypedStmtKind::If {
                        then_block,
                        else_block: None,
                        ..
                    }) = kind(*skip)
                    else {
                        return false;
                    };
                    matches!(
                        kind(*then_block),
                        Some(TypedStmtKind::Block(inner))
                            if matches!(inner.as_slice(), [only] if matches!(kind(*only), Some(TypedStmtKind::Continue)))
                    )
                });
                super::patterns::is_pattern_temporary(&name.name)
                    && skips_only
                    && matches!(kind(*store), Some(TypedStmtKind::AssignIndex { .. }))
            }
            _ => false,
        }
    }

    /// The parameter initialization `statement` of the prologue of the
    /// block `id`, seen once.
    fn prologue_statement(&mut self, id: StmtId, statement: StmtId) -> Result<(), CompilerFailure> {
        if statement.0 >= id.0 {
            return Err(invalid("a statement does not come before its parent"));
        }
        once(&mut self.seen_stmts, statement.0)?;
        if !self
            .typed_ast
            .parameter_initializations
            .contains(&statement)
        {
            return Err(invalid(
                "a parameter prologue's statement is no initialization",
            ));
        }
        self.prologue_statements.insert(statement);
        Ok(())
    }

    /// The value `value` that initializes `param` (`prologue_block`).
    fn initialization(
        &mut self,
        value: ExprId,
        param: &'t TypedParam,
    ) -> Result<(), CompilerFailure> {
        if param.default.is_none() {
            return self.parameter_input(value, None, param);
        }
        let expression = self.node(value, None)?;
        let present = super::structures::without_undefined(param.ty.clone());
        let TypedExprKind::Ternary { cond, then_, else_ } = &expression.kind else {
            return Err(invalid(
                "a defaulted parameter's initialization is no choice",
            ));
        };
        // Of the slot less `undefined`, or of the slot where the default
        // may be `undefined` itself.
        if expression.ty != present && expression.ty != param.ty {
            return Err(invalid(
                "a defaulted parameter's initialization is not of its slot less `undefined` or its slot",
            ));
        }
        // `input === undefined`.
        let test = self.node(*cond, Some(value))?;
        let TypedExprKind::Binary {
            op: BinOp::Eq,
            lhs,
            rhs,
        } = &test.kind
        else {
            return Err(invalid(
                "a defaulted parameter's test is no `=== undefined`",
            ));
        };
        if test.ty != Type::Boolean
            || !matches!(
                self.node(*rhs, Some(*cond))?,
                submilli_front_end::typed_ast::TypedExpr {
                    kind: TypedExprKind::Undefined,
                    ty: Type::Undefined,
                    ..
                }
            )
        {
            return Err(invalid(
                "a defaulted parameter's test is no `=== undefined`",
            ));
        }
        self.parameter_input(*lhs, Some(*cond), param)?;
        // The default, an expression of the function's.
        self.expression(*then_, Some(value))?;
        // The argument where it is present.
        let otherwise = self.node(*else_, Some(value))?;
        match &otherwise.kind {
            TypedExprKind::Undefined if present == Type::Undefined => Ok(()),
            TypedExprKind::Cast {
                value: input,
                target_ty,
                check: None,
            } if *target_ty == present && otherwise.ty == present => {
                self.parameter_input(*input, Some(*else_), param)
            }
            _ => Err(invalid(
                "a defaulted parameter's argument is not viewed as its slot less `undefined`",
            )),
        }
    }

    /// The read `input` of the argument passed for `param`, at its slot's
    /// type (`parameter_inputs`), the child of `parent`.
    fn parameter_input(
        &mut self,
        input: ExprId,
        parent: Option<ExprId>,
        param: &TypedParam,
    ) -> Result<(), CompilerFailure> {
        let read = self.node(input, parent)?;
        let reads = matches!(&read.kind, TypedExprKind::LocalRef { ident, boxed: false } if ident.name == param.name.name);
        if !reads || read.ty != param.ty || !self.typed_ast.parameter_inputs.contains(&input) {
            return Err(invalid(
                "a parameter's initialization reads no argument of it",
            ));
        }
        self.prologue_inputs.insert(input);
        Ok(())
    }

    /// The side tables of the parameter prologues name what the walk
    /// reached in one: each body, initialization and read of an argument.
    fn prologue_tables(&self) -> Result<(), CompilerFailure> {
        let tree = self.typed_ast;
        if tree.parameter_default_prologues.len() != self.prologue_bodies.len()
            || tree.parameter_initializations.len() != self.prologue_statements.len()
            || tree.parameter_inputs.len() != self.prologue_inputs.len()
        {
            return Err(invalid(
                "a parameter prologue's side table names nothing of a prologue of the tree",
            ));
        }
        Ok(())
    }

    /// The side tables keyed by a closure (INT-021) name closures the
    /// walk reached: a function expression's receiver is `unknown`, a
    /// closure's own name is one it binds, a nested function's closure is
    /// assigned to its name's local, and a placeholder is a `let`'s value.
    fn closure_tables(&self) -> Result<(), CompilerFailure> {
        let tree = self.typed_ast;
        let closures = tree
            .closure_this
            .keys()
            .chain(tree.closure_names.keys())
            .chain(tree.nested_function_names.keys())
            .chain(tree.placeholder_closures.iter());
        for closure in closures {
            if !self.seen_closures.contains(closure) {
                return Err(invalid(
                    "a closure's side table names no closure of the tree",
                ));
            }
        }
        if tree.closure_this.values().any(|ty| *ty != Type::Unknown) {
            return Err(invalid("a closure's receiver is not `unknown`"));
        }
        if tree
            .nested_function_names
            .keys()
            .any(|closure| !self.assigned_closures.contains(closure))
        {
            return Err(invalid(
                "a nested function's closure is not assigned to its name",
            ));
        }
        if tree
            .placeholder_closures
            .iter()
            .any(|closure| !self.declared_placeholders.contains(closure))
        {
            return Err(invalid("a placeholder closure is no `let`'s value"));
        }
        Ok(())
    }

    /// Declares the local `name` in the innermost block.
    fn declare(&mut self, name: &str) -> Result<(), CompilerFailure> {
        let Some(scope) = self.scopes.last_mut() else {
            return Err(invalid("a local declaration outside a block"));
        };
        scope.push(name.to_string());
        let count = self.in_scope.entry(name.to_string()).or_insert(0);
        *count = count.saturating_add(1);
        Ok(())
    }

    /// Checks a use of the local `name`: declared in a block around the
    /// use before it, or, from a closure, in a block around the closure
    /// at all (CD-014: a local's scope is its whole block; a use before
    /// the declaration has run throws `ReferenceError`). A use in the
    /// frame of the block before the declaration is no tree the lowering
    /// writes (the pin's TS2448).
    fn local(&self, name: &str) -> Result<(), CompilerFailure> {
        let ahead = || {
            self.ahead
                .get(name)
                .and_then(|closures| closures.last())
                .is_some_and(|closures| *closures < self.closures)
        };
        if self.in_scope.contains_key(name) || ahead() {
            Ok(())
        } else {
            Err(invalid("a local is used outside its scope"))
        }
    }

    /// Notes the names the `Let` and `Const` statements among
    /// `statements`, a block's, declare, for the closures in the block
    /// ([`Self::local`]): the names, which [`Self::leave_ahead`] takes
    /// back when the block is left.
    fn declare_ahead(&mut self, statements: &'t [StmtId]) -> Result<Vec<&'t str>, CompilerFailure> {
        let mut names = Vec::new();
        for statement in statements {
            let (TypedStmtKind::Let { name, .. } | TypedStmtKind::Const { name, .. }) =
                &self.typed_ast.try_stmt(*statement).map_err(arena)?.kind
            else {
                continue;
            };
            let name = name.name.as_str();
            self.ahead.entry(name).or_default().push(self.closures);
            names.push(name);
        }
        Ok(names)
    }

    /// Takes back the names [`Self::declare_ahead`] noted for a block
    /// being left.
    fn leave_ahead(&mut self, names: &[&'t str]) {
        for name in names {
            if let Some(closures) = self.ahead.get_mut(name) {
                closures.pop();
                if closures.is_empty() {
                    self.ahead.remove(name);
                }
            }
        }
    }

    /// The `switch` `id`: its discriminant, of the type it states; each
    /// case's labels (an `Expr` label's comparison of the held
    /// discriminant with the label, which holds the label; an enum
    /// member's value its enum's) and body, a block in which `break` ends
    /// the `switch`; its `default`'s; and, with no `default`, what its
    /// cases leave unmatched or its discriminant among the exhaustive
    /// ones, with a `default` neither.
    fn switch(
        &mut self,
        id: StmtId,
        discriminant: ExprId,
        discriminant_ty: &'t Type,
        cases: &'t [TypedSwitchCase],
        default: Option<StmtId>,
        unmatched: Option<&'t UnmatchedCases>,
    ) -> Result<(), CompilerFailure> {
        self.expression(discriminant, None)?;
        let read = self.typed_ast.try_expr(discriminant).map_err(arena)?;
        if read.ty != *discriminant_ty {
            return Err(invalid(
                "a `switch` states another type than its discriminant's",
            ));
        }
        // The discriminant a label is compared with: the `const` that holds
        // it (`#switch_<n>`).
        let held = match &read.kind {
            TypedExprKind::LocalRef { ident, .. }
                if is_role(&ident.name, super::switches::SWITCH_TEMPORARY) =>
            {
                Some(ident.name.as_str())
            }
            _ => None,
        };
        for case in cases {
            for value in &case.values {
                self.switch_value(value, held)?;
            }
        }
        match (default, unmatched) {
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "a `switch` with a `default` leaves values unmatched",
                ));
            }
            (None, Some(unmatched)) => {
                self.type_parameters_in_scope(&unmatched.values)?;
                // (Where the discriminant is a read that may find no
                // value, the `switch` states it widened with `undefined`
                // and its unmatched cases as written, row `missing-value`;
                // a read cast to its widened type keeps the cast's.)
                let written = self.typed_ast.widened_missing_reads.get(&discriminant);
                if unmatched.discriminant_ty != *discriminant_ty
                    && written != Some(&unmatched.discriminant_ty)
                {
                    return Err(invalid(
                        "a `switch`'s unmatched cases state another discriminant type",
                    ));
                }
            }
            (None, None) => {
                self.exhaustive.insert(discriminant);
            }
            (Some(_), None) => {}
        }
        let switches = self.switches;
        self.switches = switches.saturating_add(1);
        let walked = cases
            .iter()
            .map(|case| case.body)
            .chain(default)
            .try_for_each(|body| self.switch_body(body, id));
        self.switches = switches;
        walked
    }

    /// A label `value` of a `switch` whose discriminant is held in `held`.
    fn switch_value(
        &mut self,
        value: &'t TypedSwitchValue,
        held: Option<&str>,
    ) -> Result<(), CompilerFailure> {
        match value {
            TypedSwitchValue::Expr {
                label, comparison, ..
            } => {
                let compared = self.typed_ast.try_expr(*comparison).map_err(arena)?;
                let TypedExprKind::Binary {
                    op: BinOp::Eq,
                    lhs,
                    rhs,
                } = &compared.kind
                else {
                    return Err(invalid("a `case` label's comparison is no `===`"));
                };
                let left = self.typed_ast.try_expr(*lhs).map_err(arena)?;
                let reads_held = matches!(
                    (&left.kind, held),
                    (TypedExprKind::LocalRef { ident, .. }, Some(held)) if ident.name == held
                );
                if rhs != label || !reads_held {
                    return Err(invalid(
                        "a `case` label's comparison is not of the held discriminant with the label",
                    ));
                }
                self.expression(*comparison, None)
            }
            TypedSwitchValue::Enum {
                enum_name,
                member,
                value,
                ..
            } => {
                let value = match value {
                    EnumVariantPayload::Number(number) => EnumValue::Number(LiteralF64(*number)),
                    EnumVariantPayload::String(text) => EnumValue::String(text.clone()),
                };
                let found = match self.enums.get(enum_name) {
                    Some(members) => members.get(member.name.as_str()),
                    None => self
                        .externals
                        .enum_members
                        .get(&(enum_name.clone(), member.name.clone())),
                };
                if found != Some(&value) {
                    return Err(invalid(
                        "a `case` label names no member of its enum of that value",
                    ));
                }
                Ok(())
            }
            TypedSwitchValue::String { .. }
            | TypedSwitchValue::Number { .. }
            | TypedSwitchValue::Boolean { .. }
            | TypedSwitchValue::Null { .. }
            | TypedSwitchValue::Undefined { .. } => Ok(()),
        }
    }

    /// A body `body` of the `switch` `parent`: a block, which is a scope.
    fn switch_body(&mut self, body: StmtId, parent: StmtId) -> Result<(), CompilerFailure> {
        let statement = self.typed_ast.try_stmt(body).map_err(arena)?;
        if !matches!(statement.kind, TypedStmtKind::Block(_)) {
            return Err(invalid("a `switch`'s case body is no block"));
        }
        self.statement(body, Some(parent))
    }

    /// A block `block` of the `try` `parent`: its own, a catch clause's or
    /// its `finally`.
    fn try_block(&mut self, block: StmtId, parent: StmtId) -> Result<(), CompilerFailure> {
        let statement = self.typed_ast.try_stmt(block).map_err(arena)?;
        if !matches!(statement.kind, TypedStmtKind::Block(_)) {
            return Err(invalid("a `try`'s block is no block"));
        }
        self.statement(block, Some(parent))
    }

    /// The body `body` of the loop `parent`, in which `break` and
    /// `continue` end the loop or its pass.
    fn loop_body(&mut self, body: StmtId, parent: StmtId) -> Result<(), CompilerFailure> {
        self.loops = self.loops.saturating_add(1);
        let walked = self.statement(body, Some(parent));
        self.loops = self.loops.saturating_sub(1);
        walked
    }

    /// The parts of the `for` `id` in the scope of its head, in the order
    /// they run first.
    fn for_parts(
        &mut self,
        id: StmtId,
        init: &[StmtId],
        condition: Option<ExprId>,
        update: Option<StmtId>,
        body: StmtId,
    ) -> Result<(), CompilerFailure> {
        for statement in init {
            self.statement(*statement, Some(id))?;
        }
        if let Some(condition) = condition {
            self.expression(condition, None)?;
        }
        self.loop_body(body, id)?;
        if let Some(update) = update {
            self.statement(update, Some(id))?;
        }
        Ok(())
    }

    /// Leaves the innermost scope of locals: its names are in scope no
    /// more.
    fn leave_scope(&mut self) {
        for name in self.scopes.pop().unwrap_or_default() {
            if let Some(count) = self.in_scope.get_mut(&name) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.in_scope.remove(&name);
                }
            }
        }
    }

    /// Whether `value`, which a `let` declares, is a nested function's
    /// placeholder: a closure of an empty body listed in
    /// `placeholder_closures`.
    fn declares_placeholder(&self, value: ExprId) -> Result<bool, CompilerFailure> {
        let TypedExprKind::Closure {
            body: ClosureBody::Block(body),
            ..
        } = &self.typed_ast.try_expr(value).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let TypedStmtKind::Block(statements) = &self.typed_ast.try_stmt(*body).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        if !self.typed_ast.placeholder_closures.contains(&value) {
            return Ok(false);
        }
        if !statements.is_empty() {
            return Err(invalid("a placeholder closure has a body"));
        }
        Ok(true)
    }

    /// The closure `id` of the signature `params` and `return_type` (its
    /// own type parameters, `generics`, in scope): its types and its body.
    fn generic_closure(
        &mut self,
        id: ExprId,
        (generics, params, return_type): (&'t GenericParameters, &'t [TypedParam], &'t Type),
        body: &'t ClosureBody,
    ) -> Result<(), CompilerFailure> {
        for ty in params
            .iter()
            .map(|param| &param.ty)
            .chain(std::iter::once(return_type))
        {
            self.shaped(ty, "a declaration's type has no shape")?;
            self.type_parameters_in_scope(ty)?;
        }
        // A bound is no value's type: no shape of it is needed, as none is
        // of a function's (upstream's `infer/shapes.rs` collects none).
        for bound in generics.constraints.values() {
            self.type_parameters_in_scope(bound)?;
        }
        let result = self.result_type.replace(return_type);
        let walked = self.closure(id, params, body);
        self.result_type = result;
        walked
    }

    /// The closure `id` of the parameters `params` and the body `body`:
    /// its body in a frame of its own (its own loops and `return`), where
    /// its own name (`closure_names`) and its parameters are locals.
    fn closure(
        &mut self,
        id: ExprId,
        params: &'t [TypedParam],
        body: &'t ClosureBody,
    ) -> Result<(), CompilerFailure> {
        self.seen_closures.insert(id);
        let loops = std::mem::replace(&mut self.loops, 0);
        let switches = std::mem::replace(&mut self.switches, 0);
        let in_function = std::mem::replace(&mut self.in_function, true);
        let in_constructor = std::mem::replace(&mut self.in_constructor, false);
        self.closures = self.closures.saturating_add(1);
        self.scopes.push(Vec::new());
        let walked = self.closure_body(id, params, body);
        self.leave_scope();
        self.closures = self.closures.saturating_sub(1);
        self.in_function = in_function;
        self.in_constructor = in_constructor;
        self.loops = loops;
        self.switches = switches;
        walked
    }

    fn closure_body(
        &mut self,
        id: ExprId,
        params: &'t [TypedParam],
        body: &'t ClosureBody,
    ) -> Result<(), CompilerFailure> {
        if let Some(name) = self.typed_ast.closure_names.get(&id) {
            self.declare(&name.name)?;
        }
        for param in params {
            self.declare(&param.name.name)?;
        }
        // A defaulted parameter's closure opens with the parameters'
        // initializations, but for a nested function's placeholder, which
        // runs nothing.
        let defaulted = params.iter().any(initializes_in_prologue)
            && !self.typed_ast.placeholder_closures.contains(&id);
        let block = match body {
            ClosureBody::Expr(_) if defaulted => {
                return Err(invalid(
                    "a defaulted or a pattern's parameter's function runs no prologue",
                ));
            }
            ClosureBody::Expr(value) => {
                if let Some(result) = self.result_type {
                    self.converted_into(result, [*value])?;
                }
                return self.expression(*value, Some(id));
            }
            ClosureBody::Block(block) => *block,
        };
        if defaulted
            && !self
                .typed_ast
                .parameter_default_prologues
                .contains_key(&block)
        {
            return Err(invalid(
                "a defaulted or a pattern's parameter's function runs no prologue",
            ));
        }
        if !matches!(
            self.typed_ast.try_stmt(block).map_err(arena)?.kind,
            TypedStmtKind::Block(_)
        ) {
            return Err(invalid("a closure's body is no block"));
        }
        self.body_of = Some(params);
        self.statement(block, None)
    }

    /// The check `check` of the field `field` of the class `class`
    /// (O-163, `field_checks`): of the class itself, which extends
    /// another (the field redeclares one above), its test's types shaped
    /// and of the class's type parameters, its minimal target the field's
    /// read type.
    fn narrowing_check(
        &mut self,
        class: &'t TypedClassDecl,
        field: &'t submilli_front_end::typed_ast::TypedClassField,
        check: &'t submilli_front_end::typed_ast::FieldNarrowingCheck,
    ) -> Result<(), CompilerFailure> {
        use submilli_front_end::typed_ast::FieldNarrowingTest;
        if check.declaration.as_ref() != Some(&class.mangled_name) {
            return Err(invalid("a field's guard of another class"));
        }
        if class.extends.is_none() {
            return Err(invalid("a guard of a field of a class that extends none"));
        }
        if check.message.is_empty() {
            return Err(invalid("a field's guard of no message"));
        }
        let read =
            submilli_front_end::ObjectField::widen_optional(field.optional, field.ty.clone());
        if check
            .minimal_test_target
            .as_ref()
            .is_some_and(|target| *target != read)
        {
            return Err(invalid("a field's guard of another minimal target"));
        }
        match &check.test {
            FieldNarrowingTest::Shape(ty) => {
                self.shaped(ty, "a field's guard's test has no shape")?;
                self.type_parameters_in_scope(ty)?;
            }
            // (`field_checks` writes none.)
            FieldNarrowingTest::Interface(_) => {
                return Err(invalid(
                    "a field's guard by an interface's test, which the lowering does not write",
                ));
            }
            FieldNarrowingTest::Substituted
                if !super::field_checks::names_type_parameter(&read) =>
            {
                return Err(invalid(
                    "a field's guard by substitution of a type that names no type parameter",
                ));
            }
            FieldNarrowingTest::Representation => {
                return Err(invalid(
                    "a field's guard by its representation, which the lowering does not write",
                ));
            }
            FieldNarrowingTest::NonNull | FieldNarrowingTest::Substituted => {}
        }
        Ok(())
    }

    /// The class `class` the tree declares (`classes`, INT-024): its
    /// fields' types and initializers, its constructor's, methods' and
    /// accessors' signatures and bodies, each a function's body to the
    /// walk, whose `this` is the class's instance.
    fn class_declaration(&mut self, class: &'t TypedClassDecl) -> Result<(), CompilerFailure> {
        const VOID: &Type = &Type::Void;
        self.class_base(class)?;
        self.private_names(class)?;
        // An abstract method or accessor (SUB-2507, CD-030) defines
        // nothing on the prototype: TypeScript's `abstract` is no
        // `private` member's (TS1243), which the lowering refuses.
        let private_abstract = class.methods.iter().any(|method| {
            method.abstract_member && method.visibility == submilli_front_end::Visibility::Private
        }) || class.accessors.iter().any(|accessor| {
            accessor.abstract_member()
                && accessor.visibility() == submilli_front_end::Visibility::Private
        });
        if private_abstract {
            return Err(invalid("an abstract method or accessor that is private"));
        }
        let instance = Type::class_ref(
            submilli_front_end::Package(self.typed_ast.package_name.clone()),
            class.name.name.clone(),
            class.mangled_name.clone(),
            class
                .generics
                .names
                .iter()
                .cloned()
                .map(Type::TypeVar)
                .collect(),
        );
        self.type_parameters = class.generics.names.iter().map(String::as_str).collect();
        self.type_parameter_bounds = bounds_of(&class.generics);
        self.in_scope_types.clear();
        self.this_class = Some(instance);
        self.this_declaration = Some(class);
        for field in &class.fields {
            self.shaped(&field.ty, "a declaration's type has no shape")?;
            self.type_parameters_in_scope(&field.ty)?;
            // A field that narrows an inherited one is checked at its
            // reads (O-163, `field_checks`): the check of its own class,
            // of a class that extends another, of types the back end
            // lowers, its minimal target the field's own read type.
            if let Some(check) = &field.narrowing_check {
                self.narrowing_check(class, field, check)?;
            }
            // An abstract property defines no storage (CD-023).
            if field.abstract_property
                && (field.initializer.is_some() || field.auto_assigned || field.method_signature)
            {
                return Err(invalid("an abstract property that defines its storage"));
            }
            // An own property over the prototype's member is so flagged
            // where a class the class extends declares the name as a
            // method or an accessor, and nowhere else (CD-022); past the
            // tree's classes, the global scope's are not read.
            if self
                .prototype_declares(class, &field.name.name)
                .is_some_and(|declares| declares != field.over_prototype)
            {
                return Err(invalid(
                    "a field's `over_prototype` that is not whether its chain's prototype has the name",
                ));
            }
            if let Some(initializer) = field.initializer {
                if field.auto_assigned {
                    return Err(invalid("a parameter property has an initializer"));
                }
                self.scopes.clear();
                self.in_scope.clear();
                self.ahead.clear();
                self.temporaries.clear();
                self.held_temporaries.clear();
                self.held_operands.clear();
                self.scopes.push(Vec::new());
                self.expression(initializer, None)?;
                self.held_lists_in_scope()?;
            }
        }
        if let Some(constructor) = &class.constructor {
            self.in_constructor = true;
            let walked = self.member_body(&constructor.params, VOID, constructor.body);
            self.in_constructor = false;
            walked?;
        }
        for method in &class.methods {
            self.type_parameters = class
                .generics
                .names
                .iter()
                .chain(&method.generics.names)
                .map(String::as_str)
                .collect();
            self.type_parameter_bounds = bounds_of(&class.generics);
            self.type_parameter_bounds
                .extend(bounds_of(&method.generics));
            self.in_scope_types.clear();
            self.member_body(&method.params, &method.return_type, method.body)?;
        }
        self.type_parameters = class.generics.names.iter().map(String::as_str).collect();
        self.type_parameter_bounds = bounds_of(&class.generics);
        self.in_scope_types.clear();
        for accessor in &class.accessors {
            match accessor {
                TypedClassAccessor::Getter { ret_ty, body, .. } => {
                    self.member_body(&[], ret_ty, *body)?;
                }
                TypedClassAccessor::Setter { param, body, .. } => {
                    self.member_body(std::slice::from_ref(param), VOID, *body)?;
                }
            }
        }
        self.this_class = None;
        self.this_declaration = None;
        self.type_parameters.clear();
        self.type_parameter_bounds.clear();
        self.in_scope_types.clear();
        Ok(())
    }

    /// The base of the class `class` (`inheritance`, INT-063): a class of
    /// the tree or of the global scope, of no type arguments; the
    /// parameters it inherits are of a class with a base and no
    /// constructor of its own.
    fn class_base(&self, class: &TypedClassDecl) -> Result<(), CompilerFailure> {
        match &class.extends {
            Some(extends) => {
                let parameters = match self.class_declarations.get(&extends.parent) {
                    Some(parent) => Some(parent.generics.len()),
                    None if self.externals.classes.contains(&extends.parent) => {
                        self.externals.class_generics.get(&extends.parent).copied()
                    }
                    None => None,
                };
                if parameters != Some(extends.args.len()) {
                    return Err(invalid("a class's base is no class of the tree or read"));
                }
                if class.constructor.is_some() && !class.inherited_ctor_params.is_empty() {
                    return Err(invalid(
                        "a class with a constructor of its own inherits parameters",
                    ));
                }
            }
            None if !class.inherited_ctor_params.is_empty() => {
                return Err(invalid("a class with no base inherits parameters"));
            }
            None => {}
        }
        // A chain of the tree's classes ends (no cycle).
        let mut next = Some(&class.mangled_name);
        let mut steps = 0usize;
        while let Some(current) = next {
            if steps > self.class_parents.len() {
                return Err(invalid("a class extends itself"));
            }
            steps = steps.saturating_add(1);
            next = self.class_parents.get(current).copied();
        }
        Ok(())
    }

    /// An access to the private name `name` (CD-028) on the value
    /// `receiver`: the class `owner` of the tree declares it (a method
    /// where `method` says, else a field or an accessor), and the receiver
    /// is an instance of `owner` or of a class that extends it, as
    /// upstream's codegen resolves it (`private_names::LocalClasses::key`).
    fn private_access(
        &self,
        receiver: ExprId,
        owner: &MangledName,
        name: &str,
        method: bool,
    ) -> Result<(), CompilerFailure> {
        if !self.class_declarations.contains_key(owner) {
            return Err(invalid("a private name of no class of the tree"));
        }
        if !self.private_members.contains(&(owner, name, method)) {
            return Err(invalid("a private name its class does not declare"));
        }
        let receiver = self.typed_ast.try_expr(receiver).map_err(arena)?;
        // (The placeholder of a receiver that has an error, INT-026.)
        if receiver.ty == Type::Error {
            return Ok(());
        }
        let Type::ClassRef { mangled, .. } = receiver.ty.peel() else {
            return Err(invalid(
                "a private name read on a value that is no class's instance",
            ));
        };
        let mut next = Some(mangled);
        let mut steps = 0usize;
        while let Some(class) = next {
            if class == owner {
                return Ok(());
            }
            if steps > self.class_parents.len() {
                break;
            }
            steps = steps.saturating_add(1);
            next = self.class_parents.get(class).copied();
        }
        Err(invalid(
            "a private name read on an instance of no class that declares it",
        ))
    }

    /// The private names (CD-028) of the class `class`: each `Private`; a
    /// field, method or accessor's name with its `#` (a static's, in the
    /// class's static tables), which no member named by a string beside
    /// it has (the contract's `TypedClassDecl`: the class's entry keys its
    /// members by name).
    fn private_names(&self, class: &TypedClassDecl) -> Result<(), CompilerFailure> {
        let instance = class
            .fields
            .iter()
            .map(|field| {
                (
                    field.name.name.as_str(),
                    field.private_name,
                    field.visibility,
                )
            })
            .chain(class.methods.iter().map(|method| {
                (
                    method.name.name.as_str(),
                    method.private_name,
                    method.visibility,
                )
            }))
            .chain(class.accessors.iter().map(|accessor| {
                (
                    accessor.name().name.as_str(),
                    accessor.private_name(),
                    accessor.visibility(),
                )
            }));
        let statics = class
            .static_fields
            .iter()
            .map(|(name, field)| (name.as_str(), field.private_name, field.visibility));
        for members in [instance.collect::<Vec<_>>(), statics.collect::<Vec<_>>()] {
            let named: rustc_hash::FxHashSet<&str> = members
                .iter()
                .filter(|&&(_, private, _)| !private)
                .map(|&(name, _, _)| name)
                .collect();
            for &(name, private, visibility) in &members {
                if !private {
                    continue;
                }
                if !name.starts_with('#') {
                    return Err(invalid("a private name is not named with its `#`"));
                }
                if visibility != submilli_front_end::Visibility::Private {
                    return Err(invalid("a private name that is not `Private`"));
                }
                if named.contains(name) {
                    return Err(invalid(
                        "a class declares a private name and a member named by its string",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether the class `receiver`, or a class it extends, declares the
    /// property `name`: a class of the tree by its declaration; past the
    /// tree's classes, a class of the global scope by the reads the
    /// lowering noted of `receiver`'s instance (`classes`).
    fn class_declares(&self, receiver: &MangledName, name: &str) -> bool {
        let mut next = Some(receiver);
        let mut steps = 0usize;
        while let Some(class) = next {
            let Some(properties) = self.class_properties.get(class) else {
                return self
                    .externals
                    .class_fields
                    .contains(&(receiver.clone(), name.to_string()));
            };
            if properties.contains(name) {
                return true;
            }
            if steps > self.class_parents.len() {
                return false;
            }
            steps = steps.saturating_add(1);
            next = self.class_parents.get(class).copied();
        }
        false
    }

    /// Whether a class the class `class` extends declares the instance
    /// member `name` as a method or an accessor; `None` where the chain
    /// leaves the tree's classes before one does (a class of the global
    /// scope, whose members the validator does not read).
    fn prototype_declares(&self, class: &TypedClassDecl, name: &str) -> Option<bool> {
        let mut next = self.parent_of(&class.mangled_name);
        let mut steps = 0usize;
        while let Some(current) = next {
            let declaration = self.class_declarations.get(current)?;
            if declaration
                .methods
                .iter()
                .any(|method| method.name.name == name && !method.private_name)
                || declaration
                    .accessors
                    .iter()
                    .any(|accessor| accessor.name().name == name && !accessor.private_name())
            {
                return Some(true);
            }
            if steps > self.chain_bound() {
                return None;
            }
            steps = steps.saturating_add(1);
            next = self.parent_of(current);
        }
        Some(false)
    }

    /// Whether the class of the tree `receiver`, or a class of the tree it
    /// extends, declares the method `name`.
    fn class_declares_method(&self, receiver: &MangledName, name: &str) -> bool {
        let mut next = Some(receiver);
        let mut steps = 0usize;
        while let Some(class) = next {
            let Some(declaration) = self.class_declarations.get(class) else {
                return false;
            };
            if declaration
                .methods
                .iter()
                .any(|method| method.name.name == name && !method.private_name)
            {
                return true;
            }
            if steps > self.class_parents.len() {
                return false;
            }
            steps = steps.saturating_add(1);
            next = self.class_parents.get(class).copied();
        }
        false
    }

    /// Whether `ty` is a union of instances of classes (`ClassRef`s) each
    /// of which is the class `owner` or extends it.
    fn every_instance_extends(&self, ty: &Type, owner: &MangledName) -> bool {
        let Type::Union(members) = ty.peel() else {
            return false;
        };
        // (A member of a class's instance refined, `this & { … }`, is its
        // class's, I-371.)
        members.iter().all(|member| {
            class_parts(member)
                .into_iter()
                .any(|(mangled, _)| mangled == owner || self.is_ancestor(mangled, owner))
        })
    }

    /// Whether `viewed` is the view of `this` (`Narrowed` of `This`) as the
    /// instance of a class that the class of `this` neither is nor extends
    /// nor is extended by: a branch no instance of the class reaches
    /// (`receivers`, I-448, D-545).
    fn views_unreached_this(&self, viewed: &submilli_front_end::typed_ast::TypedExpr) -> bool {
        let TypedExprKind::Narrowed { source, .. } = &viewed.kind else {
            return false;
        };
        let Ok(source) = self.typed_ast.try_expr(*source) else {
            return false;
        };
        let (
            TypedExprKind::This,
            Type::ClassRef { mangled: own, .. },
            Type::ClassRef { mangled: part, .. },
        ) = (&source.kind, &source.ty, &viewed.ty)
        else {
            return false;
        };
        own != part && !self.is_ancestor(own, part) && !self.is_ancestor(part, own)
    }

    /// Whether `owner` is a class the class `class` extends, directly or
    /// through others: of the tree, or of the global scope past them (the
    /// chain the lowering noted, `externals.class_parents`).
    fn is_ancestor(&self, class: &MangledName, owner: &MangledName) -> bool {
        let mut next = self.parent_of(class);
        let mut steps = 0usize;
        while let Some(current) = next {
            if current == owner {
                return true;
            }
            if steps > self.chain_bound() {
                return false;
            }
            steps = steps.saturating_add(1);
            next = self.parent_of(current);
        }
        false
    }

    /// The body `body` of a class's member of the parameters `params` and
    /// the result `result`, as a function's body is walked.
    fn member_body(
        &mut self,
        params: &'t [TypedParam],
        result: &'t Type,
        body: StmtId,
    ) -> Result<(), CompilerFailure> {
        for ty in params
            .iter()
            .map(|param| &param.ty)
            .chain(std::iter::once(result))
        {
            self.shaped(ty, "a declaration's type has no shape")?;
            self.type_parameters_in_scope(ty)?;
        }
        parameters(params)?;
        self.scopes.clear();
        self.in_scope.clear();
        self.ahead.clear();
        self.temporaries.clear();
        self.held_temporaries.clear();
        self.held_operands.clear();
        self.scopes.push(Vec::new());
        for param in params {
            self.declare(&param.name.name)?;
        }
        let block = self.typed_ast.try_stmt(body).map_err(arena)?;
        if !matches!(block.kind, TypedStmtKind::Block(_)) {
            return Err(invalid("a class member's body is no block"));
        }
        if params.iter().any(initializes_in_prologue)
            && !self
                .typed_ast
                .parameter_default_prologues
                .contains_key(&body)
        {
            return Err(invalid(
                "a defaulted or a pattern's parameter's member runs no prologue",
            ));
        }
        self.in_function = true;
        self.body_of = Some(params);
        self.result_type = Some(result);
        self.statement(body, None)?;
        self.held_lists_in_scope()?;
        self.in_function = false;
        Ok(())
    }

    fn global(&self, mangled: &MangledName) -> Result<(), CompilerFailure> {
        if self.globals.contains(mangled) || self.externals.values.contains(mangled) {
            Ok(())
        } else {
            Err(invalid(
                "a global reference names no global of the tree or of the global scope",
            ))
        }
    }

    /// The function of the tree `mangled` names.
    fn function(&self, mangled: &MangledName) -> Result<Callee, CompilerFailure> {
        self.functions
            .get(mangled)
            .copied()
            .ok_or_else(|| invalid("a function reference names no function of the tree"))
    }

    /// What the function of the global scope `mangled` names takes.
    fn external_function(
        &self,
        mangled: &MangledName,
    ) -> Result<&'t BTreeSet<Arity>, CompilerFailure> {
        self.externals
            .functions
            .get(mangled)
            .ok_or_else(|| invalid("a call names no function of the tree or of the global scope"))
    }

    /// The property `name` of the interface `iface` is one the lowering
    /// read through its getter.
    fn property(&self, iface: &MangledName, name: &str) -> Result<(), CompilerFailure> {
        if self
            .externals
            .properties
            .contains(&(iface.clone(), name.to_string()))
        {
            Ok(())
        } else {
            Err(invalid(
                "a property read names no property of the global scope",
            ))
        }
    }

    /// The field `name` is a property the lowering read as a field of an
    /// interface of the global scope.
    fn field(&self, name: &str) -> Result<(), CompilerFailure> {
        if self.externals.fields.contains(name) {
            Ok(())
        } else {
            Err(invalid(
                "a field read names no property of the global scope",
            ))
        }
    }

    /// The held receiver and the tag the test `cond` tests it for, where it
    /// is a dispatch's (`typeof #member_n === "<tag>"`, `TypeofTag`).
    fn held_tag_test(
        &self,
        cond: ExprId,
    ) -> Result<Option<(&'t str, TypeofTagKind)>, CompilerFailure> {
        let test = self.typed_ast.try_expr(cond).map_err(arena)?;
        let TypedExprKind::TypeofTag { value, tag } = &test.kind else {
            return Ok(None);
        };
        let value = self.typed_ast.try_expr(*value).map_err(arena)?;
        Ok(match &value.kind {
            TypedExprKind::LocalRef { ident, .. }
                if is_held_receiver(&ident.name)
                    || is_role(&ident.name, super::assignments::UPDATED_TEMPORARY)
                    || is_role(&ident.name, super::instantiated_parts::GENERIC_TEMPORARY) =>
            {
                Some((ident.name.as_str(), *tag))
            }
            _ => None,
        })
    }

    /// The held receiver and the kind of object the test `cond` tests it
    /// for, where it is a dispatch's or a write's by an object's kind
    /// (`dispatch`'s `array_test`, `Array.isArray(#member_n)`, and `#member_n
    /// instanceof Uint8Array`, INT-120).
    fn held_kind_test(
        &self,
        cond: ExprId,
    ) -> Result<Option<(&'t str, ObjectKind)>, CompilerFailure> {
        let test = self.typed_ast.try_expr(cond).map_err(arena)?;
        let (value, kind) = match &test.kind {
            TypedExprKind::InstanceOf {
                value,
                class: Type::Uint8Array,
            } => (*value, ObjectKind::Bytes),
            TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                member: Member::Named(name),
                type_args,
                args,
                ..
            } if *iface == mangle::prelude("ArrayConstructor")
                && name.name == "isArray"
                && type_args.is_empty()
                && let [argument] = args.as_slice()
                && matches!(
                    &self.typed_ast.try_expr(*receiver).map_err(arena)?.kind,
                    TypedExprKind::GlobalRef { mangled, .. } if *mangled == mangle::prelude("Array")
                ) =>
            {
                (argument.expr, ObjectKind::Array)
            }
            _ => return Ok(None),
        };
        let value = self.typed_ast.try_expr(value).map_err(arena)?;
        Ok(match &value.kind {
            TypedExprKind::LocalRef { ident, .. } if is_held_receiver(&ident.name) => {
                Some((ident.name.as_str(), kind))
            }
            _ => None,
        })
    }

    /// Pushes what a block of an `if` whose condition is the test of a
    /// held receiver's class (`tested`) or kind (`kind_tested`) proves of
    /// it: what the test holds in its `then` (`holds`), what it excludes in
    /// its `else`.
    fn push_proven(
        &mut self,
        tested: Option<(&'t str, &'t MangledName)>,
        kind_tested: Option<(&'t str, ObjectKind)>,
        holds: bool,
    ) {
        if let Some((held, class)) = tested {
            self.proven_classes.push((held, class, holds));
        }
        if let Some((held, kind)) = kind_tested {
            self.proven_kinds.push((held, kind, holds));
        }
    }

    /// Pops what [`Self::push_proven`] pushed.
    fn pop_proven(
        &mut self,
        tested: Option<(&'t str, &'t MangledName)>,
        kind_tested: Option<(&'t str, ObjectKind)>,
    ) {
        if tested.is_some() {
            self.proven_classes.pop();
        }
        if kind_tested.is_some() {
            self.proven_kinds.pop();
        }
    }

    /// The held receiver and the class the test `cond` tests it for, where
    /// it is a dispatch's or a write's by class (`#member_n instanceof C`,
    /// `#object_n instanceof C`: `InstanceOf` of a held value).
    fn held_class_test(
        &self,
        cond: ExprId,
    ) -> Result<Option<(&'t str, &'t MangledName)>, CompilerFailure> {
        let test = self.typed_ast.try_expr(cond).map_err(arena)?;
        let TypedExprKind::InstanceOf { value, class } = &test.kind else {
            return Ok(None);
        };
        let Type::ClassRef { mangled, .. } = class else {
            return Ok(None);
        };
        let value = self.typed_ast.try_expr(*value).map_err(arena)?;
        Ok(match &value.kind {
            TypedExprKind::LocalRef { ident, .. }
                if is_held_receiver(&ident.name)
                    || is_role(&ident.name, super::member_writes::OBJECT_TEMPORARY) =>
            {
                Some((ident.name.as_str(), mangled))
            }
            _ => None,
        })
    }

    /// Whether the enclosing tests (`proven_classes`, `proven_tags`) prove
    /// every value the held receiver `held`, of the type `held_ty`, may
    /// hold where it is read an instance of the class of `target` (a class's
    /// instance, or one refined, `this & { … }`): a test of it (or of a
    /// class that extends it) holds, or every member of its union that no
    /// test excludes is an instance of it or of a class that extends it;
    /// and every such member of the class itself holds what its type
    /// arguments are in `target`'s (`unknown` holds any).
    fn proves_instance(&self, held: &str, held_ty: &Type, target: &Type) -> bool {
        // (Of a view of several class parts, `A & C`, each part proven.)
        let parts = class_parts(target);
        !parts.is_empty()
            && parts
                .into_iter()
                .all(|(class, target_args)| self.proves_class(held, held_ty, class, target_args))
    }

    /// [`Self::proves_instance`] of one class part of the view, the class
    /// `class` at the type arguments `target_args`.
    fn proves_class(
        &self,
        held: &str,
        held_ty: &Type,
        class: &MangledName,
        target_args: &[Type],
    ) -> bool {
        // (A held receiver of a type parameter's value, `T extends A | B`,
        // is an instance of what its bound's members are, I-443, each type
        // parameter among them through its own bound: `bound_members`.)
        // A value of `T & {}` is one of `T`, asked where the form as it is
        // does not prove the class.
        [false, true].into_iter().any(|through_refinements| {
            let members = self.bound_members(Some(held), held_ty, through_refinements);
            self.proves_class_of(held, &members, class, target_args)
        })
    }

    /// [`Self::proves_class`] of a held value of one of `members`.
    fn proves_class_of(
        &self,
        held: &str,
        members: &[Type],
        class: &MangledName,
        target_args: &[Type],
    ) -> bool {
        // Each member of the class itself holds what its type arguments are
        // in `target`'s (`unknown` holds any), which are the unions of every
        // member's.
        let arguments_held = |member: &Type| {
            class_parts(member)
                .into_iter()
                .filter(|(mangled, _)| *mangled == class)
                .all(|(_, args)| {
                    args.len() == target_args.len()
                        && target_args
                            .iter()
                            .zip(args)
                            .all(|(view, arg)| *view == Type::Unknown || unites(view, arg))
                })
        };
        let tests: Vec<(&MangledName, bool)> = self
            .proven_classes
            .iter()
            .filter(|(tested, _, _)| *tested == held)
            .map(|(_, tested, is)| (*tested, *is))
            .collect();
        // A test of the class itself (each class's branch's), then of a class
        // that extends it.
        let tested = tests.iter().any(|(tested, is)| *is && *tested == class)
            || tests
                .iter()
                .any(|(tested, is)| *is && self.is_ancestor(tested, class));
        if tested {
            return members.iter().all(arguments_held);
        }
        // Else every member no test excludes is an instance of the class: the
        // failed tests as a set, each member's ancestry walked once. (A member
        // of several class parts, `A & B`, is excluded by a failed test of a
        // class any of them extends, and is an instance of the class where
        // any of them extends it.)
        let failed: BTreeSet<&MangledName> = tests
            .iter()
            .filter(|(_, is)| !*is)
            .map(|(tested, _)| *tested)
            .collect();
        let mut any = false;
        for member in members {
            let parts = class_parts(member);
            let excluded_by_class = parts
                .iter()
                .any(|(mangled, _)| self.ancestry_meets(mangled, &failed));
            let tag = typeof_tag_of(member);
            let excluded_by_tag = self
                .proven_tags
                .iter()
                .filter(|(tested, _, _)| *tested == held)
                .any(|(_, tested, is)| (*tested == tag) != *is);
            if excluded_by_class || excluded_by_tag {
                continue;
            }
            any = true;
            let instance = parts
                .iter()
                .any(|(mangled, _)| *mangled == class || self.is_ancestor(mangled, class));
            if !instance || !arguments_held(&member) {
                return false;
            }
        }
        any
    }

    /// Whether the class `class`, or a class it extends, is one of `set`:
    /// its chain walked once, bounded as [`Self::is_ancestor`]'s.
    fn ancestry_meets(&self, class: &MangledName, set: &BTreeSet<&MangledName>) -> bool {
        if set.is_empty() {
            return false;
        }
        let mut next = Some(class);
        let mut steps = 0usize;
        while let Some(current) = next {
            if set.contains(current) {
                return true;
            }
            if steps > self.chain_bound() {
                return false;
            }
            steps = steps.saturating_add(1);
            next = self.parent_of(current);
        }
        false
    }

    /// The `Ternary` of the held form of an optional chain (`chains`,
    /// INT-062), whose `Sequence` of the type `ty` declares `stmts` and
    /// gives `result`: one `#chain_n` held, of a type that may be nullish,
    /// and the `Ternary` of the sequence's type that tests it, whose `then`
    /// is the chain's value where its `?.` found none (`undefined`, or
    /// `true` for a `delete`); `None` for a sequence that holds no chain's
    /// value.
    fn chain_form(
        &self,
        stmts: &[StmtId],
        result: ExprId,
        ty: &Type,
    ) -> Result<Option<ExprId>, CompilerFailure> {
        // A call's `?.` of a member holds the member's receiver first
        // (`#object_n`, which the call passes as `this`: `chains`'
        // `call_receiver`, CD-020 (b)).
        let held_receiver = |id: StmtId| -> Result<bool, CompilerFailure> {
            Ok(matches!(
                &self.typed_ast.try_stmt(id).map_err(arena)?.kind,
                TypedStmtKind::Const { name, .. }
                    if is_role(&name.name, super::member_writes::OBJECT_TEMPORARY)
            ))
        };
        let (first, rest, stripped) = match stmts {
            [receiver, first, rest @ ..] if held_receiver(*receiver)? => (first, rest, true),
            [first, rest @ ..] => (first, rest, false),
            [] => return Ok(None),
        };
        let TypedStmtKind::Const { name, .. } =
            &self.typed_ast.try_stmt(*first).map_err(arena)?.kind
        else {
            return Ok(None);
        };
        if !is_role(&name.name, super::chains::CHAIN_TEMPORARY) {
            return Ok(None);
        }
        let ternary = self.typed_ast.try_expr(result).map_err(arena)?;
        let TypedExprKind::Ternary { cond, then_, else_ } = &ternary.kind else {
            return Err(invalid("an optional chain's held value is not tested"));
        };
        let absent = self.typed_ast.try_expr(*then_).map_err(arena)?;
        if matches!(absent.kind, TypedExprKind::Null) {
            // (One statement: the kept form holds no receiver.)
            if stripped || !rest.is_empty() || self.kept_form(&name.name, result, ty)?.is_none() {
                return Err(invalid("an optional chain's held value is not tested"));
            }
            return Ok(Some(result));
        }
        let absent_fits = match &absent.kind {
            // (`void`'s value is `undefined`: an instantiation expression
            // keeps it, `chains`' `lower_held_present`, I-414.)
            TypedExprKind::Undefined => {
                absent.ty == Type::Undefined
                    && (*ty == Type::Unknown
                        || holds(ty, &Type::Undefined)
                        || holds(ty, &Type::Void))
            }
            TypedExprKind::Boolean(true) => absent.ty == Type::Boolean && *ty == Type::Boolean,
            // An asserted chain's `!` of its `undefined`, which throws
            // (`chains`' `ChainEnd::Asserted`, I-396), of the chain's type.
            TypedExprKind::NonNullAssert { value } => {
                absent.ty == *ty && self.is_asserted_absent(*value, ty)?
            }
            // A chain whose `?.` tests a read that may find no value, of a
            // type with no room for `undefined`: its held missing value
            // (`chains`' `missing_absent`, INT-140).
            // Of an element of an empty array that TypeScript types as never
            // nullish, `undefined` as a value of any type (`held_elements`).
            TypedExprKind::Sequence { stmts, result } => {
                self.is_missing_absent(*then_, ty)?
                    || match self.held_ruled_out(stmts, *result)? {
                        Some(held) => {
                            let held = self.typed_ast.try_expr(held).map_err(arena)?;
                            absent.ty == Type::Never
                                && matches!(held.kind, TypedExprKind::Undefined)
                        }
                        None => false,
                    }
            }
            _ => false,
        };
        let tested = self.chain_test(*cond)?;
        if !rest.is_empty()
            || ternary.ty != *ty
            || !absent_fits
            || tested != Some(name.name.as_str())
        {
            return Err(invalid("an optional chain's held value is not tested"));
        }
        Ok(Some(result))
    }

    /// The bound in scope of the type parameter `ty` names (`T`, or the
    /// prelude's `NonNullable<T>` of it), without its `null`, `undefined`
    /// and `void` members; `None` for any other type or a type parameter of
    /// no bound.
    fn present_bound(&self, ty: &Type) -> Option<Type> {
        let (name, non_nullable) = instantiated_parameter(ty)?;
        // (Through bounds that are type parameters or unions of them,
        // `F extends G | null`: `bound_members`.)
        self.type_parameter_bounds.get(name.as_str())?;
        // (Only `NonNullable<F>` leaves out the bound's `null`, `undefined`
        // and `void`: a plain `F` of such a bound is no view of a function.)
        let members = self.bound_members(None, &Type::TypeVar(name.clone()), false);
        let nullish =
            |member: &Type| matches!(member.peel(), Type::Null | Type::Undefined | Type::Void);
        if !non_nullable && members.iter().any(nullish) {
            return None;
        }
        let present: Vec<Type> = members
            .into_iter()
            .filter(|member| !nullish(member))
            .collect();
        // (A type parameter of no bound left among them proves no view.)
        if present
            .iter()
            .any(|member| matches!(member.peel(), Type::TypeVar(_)))
        {
            return None;
        }
        Some(Type::union(present))
    }

    /// Whether `part` is the bound of the type parameter `ty` names
    /// ([`Self::present_bound`]), or a part of it ([`Self::reaches_part`]),
    /// each member of a union that any value is of: with no test, a value of
    /// a `F extends typeof id | number` is no function.
    fn is_present_bound(&self, ty: &Type, part: &Type) -> bool {
        self.present_bound(ty).is_some_and(|bound| {
            bound == *part
                || match unlabeled(&bound) {
                    Type::Union(members) => {
                        let mut present = members
                            .iter()
                            .filter(|member| !holds_no_present_value(member))
                            .peekable();
                        present.peek().is_some()
                            && present.all(|member| self.reaches_part(member, part))
                    }
                    bound => self.reaches_part(bound, part),
                }
        })
    }

    /// Whether `ty` is a union each of whose members is, or is bounded by,
    /// `part` ([`Self::reaches_part`]): one function type written more than
    /// once (`typeof id | U` of a `U extends typeof id`).
    fn views_one_function(&self, ty: &Type, part: &Type) -> bool {
        matches!(unlabeled(ty), Type::Union(members)
            if members.iter().all(|member| self.reaches_part(member, part)))
    }

    /// Whether a value of `ty` may be one of `part`: `ty` itself, a part of
    /// it, an intersection (`(<T>(x: T) => T) & { tag: number }`), a member
    /// of it, or one of these of the bound of a type parameter among them
    /// (`F & { tag: number }`), each looked at once; or where a conditional
    /// type or a generic indexed access is among them, whose constraint the
    /// validator does not know.
    fn reaches_part(&self, ty: &Type, part: &Type) -> bool {
        let mut expanded: BTreeSet<&str> = BTreeSet::new();
        let mut pending: Vec<&Type> = vec![ty];
        while let Some(next) = pending.pop() {
            if next == part || is_conditional_value(next) || instantiated_access(next) {
                return true;
            }
            if let Some((name, _)) = instantiated_parameter(next) {
                if expanded.insert(name.as_str())
                    && let Some(bound) = self.type_parameter_bounds.get(name.as_str())
                {
                    pending.push(bound);
                }
                continue;
            }
            match unlabeled(next) {
                Type::Intersection(parts) | Type::Union(parts) => pending.extend(parts),
                Type::Refined { original, ty } => pending.extend([&**original, &**ty]),
                _ => {}
            }
        }
        false
    }

    /// The members of `ty` with each type parameter among them replaced by
    /// its bound's members in turn, as TypeScript's `getBaseConstraintOfType`
    /// flattens them (`T` of `T extends U | C`, `U extends A | B`, is `A | B |
    /// C`); a type parameter of no bound stays. Each type parameter is
    /// expanded once: the walk is linear in the bounds in scope. Of the
    /// values the temporary `held` holds, a generic form the lowering noted
    /// is its bound's instance (`Externals`' `instance_bounds`).
    /// `through_refinements` takes a refined type parameter (`T & {}`) for the
    /// type parameter.
    fn bound_members(&self, held: Option<&str>, ty: &Type, through_refinements: bool) -> Vec<Type> {
        // (A type that is neither a union nor a type parameter is its own
        // member, peeled, as a held type was read before.)
        let instances = held.and_then(|held| self.externals.instance_bounds.get(held));
        let instance = |ty: &Type| instances.and_then(|instances| instances.get(unlabeled(ty)));
        let mut members = Vec::new();
        let mut expanded: BTreeSet<&str> = BTreeSet::new();
        let mut pending: Vec<&Type> = vec![ty];
        while let Some(next) = pending.pop() {
            if let Some(instance) = instance(next) {
                members.push(instance.clone());
                continue;
            }
            let next = match refined_parameter(next) {
                Some(parameter) if through_refinements => parameter,
                _ => next,
            };
            match next.peel() {
                Type::Union(parts) => pending.extend(parts.iter().rev()),
                Type::TypeVar(name) => match self.type_parameter_bounds.get(name.as_str()) {
                    Some(bound) => {
                        if expanded.insert(name.as_str()) {
                            pending.push(bound);
                        }
                    }
                    None => members.push(next.clone()),
                },
                _ => members.push(next.clone()),
            }
        }
        members
    }

    /// The `Ternary`s of a held form that keeps its value where it is
    /// absent ([`Self::kept_form`]), `test` the first, each with whether its
    /// `else` is where the held value is present; `None` for any other
    /// held form.
    fn kept_tests_of(&self, test: ExprId) -> Result<Option<Vec<(ExprId, bool)>>, CompilerFailure> {
        let ternary = self.typed_ast.try_expr(test).map_err(arena)?;
        let TypedExprKind::Ternary { cond, .. } = &ternary.kind else {
            return Ok(None);
        };
        let Some((held, _, _)) = self.held_comparison(*cond)? else {
            return Ok(None);
        };
        self.kept_form(held, test, &ternary.ty)
    }

    /// The tests of the held value `held` (`#chain_n`) kept where it is
    /// absent (`chains`' `lower_held_present`, an instantiation
    /// expression's, I-414), where `test`, of the form's type `ty`, is
    /// `#chain_n === null ? null : <otherwise>` (the `null`, of the type
    /// `null`, its `then`, of a `ty` that holds `null`), and `otherwise`
    /// either `#chain_n === undefined ? undefined : <the instance>` of the
    /// type `ty` (the `undefined`, of the type `undefined`, its `then`, of a
    /// `ty` that holds `undefined` or `void`), or, where the held value's
    /// tree type holds neither `undefined` nor `void`, the instance: each
    /// test with whether its `else` is where the held value is present.
    /// `None` for any other form. One criterion, which `chain_form` and the
    /// walk's registration both ask.
    fn kept_form(
        &self,
        held: &str,
        test: ExprId,
        ty: &Type,
    ) -> Result<Option<Vec<(ExprId, bool)>>, CompilerFailure> {
        let ternary = self.typed_ast.try_expr(test).map_err(arena)?;
        let TypedExprKind::Ternary { cond, then_, else_ } = &ternary.kind else {
            return Ok(None);
        };
        let null = self.typed_ast.try_expr(*then_).map_err(arena)?;
        let Some((tested, held_ty, Type::Null)) = self.held_comparison(*cond)? else {
            return Ok(None);
        };
        if tested != held
            || ternary.ty != *ty
            || !matches!(null.kind, TypedExprKind::Null)
            || null.ty != Type::Null
            || !holds(ty, &Type::Null)
        {
            return Ok(None);
        }
        let inner = self.typed_ast.try_expr(*else_).map_err(arena)?;
        let inner_test = match &inner.kind {
            TypedExprKind::Ternary { cond, then_, .. } => match self.held_comparison(*cond)? {
                Some((inner_held, _, Type::Undefined)) if inner_held == held => Some(*then_),
                _ => None,
            },
            _ => None,
        };
        let Some(undefined) = inner_test else {
            let may_be_undefined = match held_ty.peel() {
                Type::Union(members) => members
                    .iter()
                    .any(|member| matches!(member.peel(), Type::Undefined | Type::Void)),
                other => matches!(other, Type::Undefined | Type::Void),
            };
            // (Nor a form whose type holds `undefined`: a type parameter's
            // value the checker's facts test for both, whose tree type
            // names neither.)
            let may_be_undefined =
                may_be_undefined || holds(ty, &Type::Undefined) || holds(ty, &Type::Void);
            return Ok((!may_be_undefined).then(|| vec![(test, true)]));
        };
        let undefined = self.typed_ast.try_expr(undefined).map_err(arena)?;
        let fits = inner.ty == *ty
            && matches!(undefined.kind, TypedExprKind::Undefined)
            && undefined.ty == Type::Undefined
            && (holds(ty, &Type::Undefined) || holds(ty, &Type::Void));
        Ok(fits.then(|| vec![(test, false), (*else_, true)]))
    }

    /// The held value of an optional chain and the absent value `id`
    /// compares it with, where `id` is `#chain_n === undefined` or
    /// `#chain_n === null`: its name, its type and the absent value's type.
    fn held_comparison(
        &self,
        id: ExprId,
    ) -> Result<Option<(&'t str, &'t Type, Type)>, CompilerFailure> {
        let test = self.typed_ast.try_expr(id).map_err(arena)?;
        let TypedExprKind::Binary {
            op: BinOp::Eq,
            lhs,
            rhs,
        } = &test.kind
        else {
            return Ok(None);
        };
        let held = self.typed_ast.try_expr(*lhs).map_err(arena)?;
        let TypedExprKind::LocalRef { ident, .. } = &held.kind else {
            return Ok(None);
        };
        if !is_role(&ident.name, super::chains::CHAIN_TEMPORARY) {
            return Ok(None);
        }
        let absent = match &self.typed_ast.try_expr(*rhs).map_err(arena)?.kind {
            TypedExprKind::Undefined => Type::Undefined,
            TypedExprKind::Null => Type::Null,
            _ => return Ok(None),
        };
        Ok(Some((ident.name.as_str(), &held.ty, absent)))
    }

    /// Whether `value` is the `undefined` an asserted chain's `!` asserts
    /// where a `?.` found no value (`chains`' `asserted_absent`): `Sequence
    /// { const #absent_n: T | undefined = undefined } #absent_n`, `T` the
    /// chain's type `ty`.
    fn is_asserted_absent(&self, value: ExprId, ty: &Type) -> Result<bool, CompilerFailure> {
        let held = self.typed_ast.try_expr(value).map_err(arena)?;
        let TypedExprKind::Sequence { stmts, result } = &held.kind else {
            return Ok(false);
        };
        let [declared] = stmts.as_slice() else {
            return Ok(false);
        };
        let TypedStmtKind::Const {
            name,
            ty: declared_ty,
            value: undefined,
            ..
        } = &self.typed_ast.try_stmt(*declared).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let held_ty = Type::union(vec![ty.clone(), Type::Undefined]);
        let undefined = self.typed_ast.try_expr(*undefined).map_err(arena)?;
        let read = self.typed_ast.try_expr(*result).map_err(arena)?;
        Ok(is_role(&name.name, super::chains::ABSENT_TEMPORARY)
            && *declared_ty == held_ty
            && held.ty == held_ty
            && matches!(undefined.kind, TypedExprKind::Undefined)
            && matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name.name))
    }

    /// Whether `value` is the missing value a chain of type `ty` gives where
    /// a `?.` that tests a read that may find no value finds none
    /// (`chains`' `missing_absent`): `Sequence { const #missing_n: T |
    /// undefined = undefined } #missing_n`, a held local (stored with
    /// `undefined`, `widened_bindings`, and holding a read,
    /// `maybe_missing_locals`; its `undefined` listed as a read that found no
    /// value, `widened_missing_reads`, CD-047) read at the chain's type, its
    /// written type `T` or, where the missing-reads pass widened the chain,
    /// its storage (a temporary's read, checked as any): a use of it at `T`
    /// throws the read's `MissingValueError`, the widened one takes
    /// `undefined`.
    fn is_missing_absent(&self, value: ExprId, ty: &Type) -> Result<bool, CompilerFailure> {
        let held = self.typed_ast.try_expr(value).map_err(arena)?;
        let TypedExprKind::Sequence { stmts, result } = &held.kind else {
            return Ok(false);
        };
        let [declared] = stmts.as_slice() else {
            return Ok(false);
        };
        let TypedStmtKind::Const {
            name,
            ty: declared_ty,
            value: undefined_id,
            ..
        } = &self.typed_ast.try_stmt(*declared).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let written = self.typed_ast.written_binding_type(name.span, declared_ty);
        let undefined = self.typed_ast.try_expr(*undefined_id).map_err(arena)?;
        let read = self.typed_ast.try_expr(*result).map_err(arena)?;
        Ok(is_role(&name.name, super::chains::MISSING_TEMPORARY)
            && self.typed_ast.widened_bindings.contains(&name.span)
            && self.typed_ast.maybe_missing_locals.contains_key(&name.span)
            && *declared_ty == Type::union(vec![written, Type::Undefined])
            && held.ty == *ty
            && read.ty == *ty
            && matches!(undefined.kind, TypedExprKind::Undefined)
            && self
                .typed_ast
                .widened_missing_reads
                .contains_key(undefined_id)
            && matches!(&read.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == name.name))
    }

    /// The held value of an optional chain the test `cond` tests (`chains`):
    /// `#chain_n === undefined`, `#chain_n === null`, or both under `||`,
    /// each where the value's declared type holds it.
    fn chain_test(&self, cond: ExprId) -> Result<Option<&'t str>, CompilerFailure> {
        let compared = |id: ExprId| self.held_comparison(id);
        let test = self.typed_ast.try_expr(cond).map_err(arena)?;
        let (held, held_ty, absent) = match &test.kind {
            TypedExprKind::Binary {
                op: BinOp::Or,
                lhs,
                rhs,
            } => match (compared(*lhs)?, compared(*rhs)?) {
                (Some((first, held_ty, Type::Undefined)), Some((second, _, Type::Null)))
                    if first == second =>
                {
                    (first, held_ty, vec![Type::Undefined, Type::Null])
                }
                (Some(_), _) | (_, Some(_)) => {
                    return Err(invalid("an optional chain's test is not of its held value"));
                }
                (None, None) => return Ok(None),
            },
            _ => match compared(cond)? {
                Some((held, held_ty, absent)) => (held, held_ty, vec![absent]),
                None => return Ok(None),
            },
        };
        // The test leaves out the nullish values the held value's type
        // has (`void`'s value is `undefined`).
        let members: Vec<&Type> = match held_ty.peel() {
            Type::Union(members) => members.iter().collect(),
            other => vec![other],
        };
        let has = |kind: &Type| {
            members.iter().any(|member| {
                let member = member.peel();
                member == kind || (*kind == Type::Undefined && *member == Type::Void)
            })
        };
        // (A test of a value the type names neither for, which the
        // checker's facts say it may be, `chains`' `absent_kinds`, is no
        // defect: it is false where the value is never so.)
        let fits = [Type::Undefined, Type::Null]
            .into_iter()
            .all(|kind| !has(&kind) || absent.contains(&kind));
        if !fits {
            return Err(invalid("an optional chain's test is not of its held value"));
        }
        Ok(Some(held))
    }

    /// Whether `stmt` is the test of a guarded local's flag (`guarded`,
    /// INT-072): `if (!#ready_n) { throw … }`, whose one statement is a
    /// `throw`, so no jump leaves the value it is a sequence's test of.
    fn is_guard_test(&self, stmt: StmtId) -> Result<bool, CompilerFailure> {
        let TypedStmtKind::If {
            condition,
            then_block,
            else_block: None,
        } = &self.typed_ast.try_stmt(stmt).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let TypedExprKind::Unary {
            op: submilli_front_end::UnOp::Not,
            operand,
        } = &self.typed_ast.try_expr(*condition).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let TypedExprKind::LocalRef { ident, .. } =
            &self.typed_ast.try_expr(*operand).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        if !is_role(&ident.name, super::guarded::READY_TEMPORARY) {
            return Ok(false);
        }
        let TypedStmtKind::Block(throws) =
            &self.typed_ast.try_stmt(*then_block).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let [throw] = throws.as_slice() else {
            return Ok(false);
        };
        Ok(matches!(
            self.typed_ast.try_stmt(*throw).map_err(arena)?.kind,
            TypedStmtKind::Throw { .. }
        ))
    }

    /// The declarations of a dispatch's temporaries (`dispatch`,
    /// INT-030): each a `Const` of a name that begins with `#`, which no
    /// source name does, declared in the innermost scope.
    fn held_values(&mut self, stmts: &[StmtId]) -> Result<(), CompilerFailure> {
        let mut after_receiver = false;
        // The temporary of an assignment used as a value (INT-020, INT-034),
        // which the next statement writes (after the key held by its name,
        // for a write by a key that may name a member).
        let mut assigned: Option<&str> = None;
        let mut held_key: Option<&str> = None;
        // The value an assignment pattern used as a value takes apart
        // (`assignment_patterns`, INT-059), which the next statement, a
        // block of the pattern's statements, does.
        let mut destructured = false;
        // The value a cast by members tests.
        let mut cast: Option<(&str, &Type)> = None;
        for stmt in stmts {
            let statement = self.typed_ast.try_stmt(*stmt).map_err(arena)?;
            if std::mem::take(&mut destructured) {
                let TypedStmtKind::Block(writes) = &statement.kind else {
                    return Err(invalid(
                        "an assignment pattern used as a value takes nothing apart",
                    ));
                };
                // Its statements hold and write (a temporary, a name's, a
                // property's or an element's write, a write by a key's
                // name, `keyed`, whose branches' blocks write too), and
                // take an iterator's steps (`pattern_steps`, INT-061, whose
                // `break` ends the rest's own loop): no jump leaves the
                // value. A work list.
                let mut pending: Vec<(StmtId, StmtId)> =
                    writes.iter().map(|write| (*write, *stmt)).collect();
                while let Some((write, parent)) = pending.pop() {
                    // (A child comes before its parent, as `statement`
                    // holds: the walk ends.)
                    if write.0 >= parent.0 {
                        return Err(invalid("a statement does not come before its parent"));
                    }
                    // (A guarded local's test before its write, `guarded`,
                    // whose one statement is a `throw`, INT-072.)
                    if self.is_step(write) || self.is_guard_test(write)? {
                        continue;
                    }
                    match &self.typed_ast.try_stmt(write).map_err(arena)?.kind {
                        TypedStmtKind::Const { .. }
                        | TypedStmtKind::AssignLocal { .. }
                        | TypedStmtKind::AssignGlobal { .. }
                        | TypedStmtKind::AssignField { .. }
                        | TypedStmtKind::AssignIndex { .. }
                        | TypedStmtKind::SuperSet { .. }
                        // A write JavaScript rejects at run time
                        // (`classes`' `StaticWritten::Throws`).
                        | TypedStmtKind::Throw { .. } => {}
                        // A static accessor's setter called, an own
                        // property's define too (`classes`,
                        // `static_shadows`).
                        // (Beside errors, one of a class whose layout they
                        // leave unknown.)
                        TypedStmtKind::Expr(call)
                            if self.with_errors || self.static_setter_call(*call)?.is_some() => {}
                        TypedStmtKind::If {
                            then_block,
                            else_block,
                            ..
                        } => {
                            pending.push((*then_block, write));
                            pending.extend(else_block.map(|otherwise| (otherwise, write)));
                        }
                        TypedStmtKind::Block(inner) => {
                            pending.extend(inner.iter().map(|child| (*child, write)));
                        }
                        _ => {
                            return Err(invalid(
                                "an assignment pattern used as a value runs a statement that writes nothing",
                            ));
                        }
                    }
                }
                self.statement(*stmt, None)?;
                continue;
            }
            // A guarded local's test between the held value and its write
            // (`guarded`, INT-072): the write still follows.
            if assigned.is_some() && self.is_guard_test(*stmt)? {
                self.statement(*stmt, None)?;
                continue;
            }
            // The tests of a value cast by its members (`member_casts`), which
            // follow its declaration.
            if let Some(held) = cast {
                self.cast_steps(*stmt, held)?;
                self.statement(*stmt, None)?;
                continue;
            }
            once(&mut self.seen_stmts, stmt.0)?;
            // (So is the receiver a write by the kind of its values holds
            // as a dispatch does, `keyed`'s `write_by_element`, INT-120.)
            let declares = matches!(&statement.kind, TypedStmtKind::Const { name, .. }
                if is_role(&name.name, super::dispatch::KEY_TEMPORARY)
                    || is_held_receiver(&name.name));
            if let Some(held) = assigned.filter(|_| !declares) {
                // A generic value written converted at the target's type
                // (`assignments`' `converted_for_write`, INT-048): its
                // instance, held, is what the write reads.
                if let Some((instance, ty, value)) = self.instance_of_held(&statement.kind, held)? {
                    if self.temporaries.insert(instance, ty).is_some() {
                        return Err(invalid("a temporary is declared twice"));
                    }
                    self.shaped(ty, "a declaration's type has no shape")?;
                    self.type_parameters_in_scope(ty)?;
                    self.expression(value, None)?;
                    self.declare(instance)?;
                    assigned = Some(instance);
                    continue;
                }
                self.write_of_held(&statement.kind, held, held_key)?;
                assigned = None;
                held_key = None;
                after_receiver = false;
                continue;
            }
            // A key that is a name, run right after the held receiver it
            // names (`dispatch`'s `held_key`, INT-031).
            if let TypedStmtKind::Expr(read) = &statement.kind {
                if !std::mem::take(&mut after_receiver) {
                    return Err(invalid("a sequence declares no temporary"));
                }
                self.expression(*read, None)?;
                continue;
            }
            let TypedStmtKind::Const {
                name, ty, value, ..
            } = &statement.kind
            else {
                return Err(invalid("a sequence declares no temporary"));
            };
            // A dispatch's held receiver, callee or argument
            // (`dispatch`'s roles), each declared once; the value an
            // assignment pattern takes apart.
            destructured = super::patterns::is_pattern_temporary(&name.name);
            if !is_temporary(&name.name) && !destructured {
                return Err(invalid("a sequence declares no temporary"));
            }
            if self.temporaries.insert(&name.name, ty).is_some() {
                return Err(invalid("a temporary is declared twice"));
            }
            // A held value that holds a read (row `missing-value`,
            // D-767): stored widened, and read at its written type, which
            // the back end tests by the read's message.
            if self.typed_ast.widened_bindings.contains(&name.span)
                && self.typed_ast.maybe_missing_locals.contains_key(&name.span)
            {
                // (One of a type with no value holds `undefined` alone.)
                let written = match ty {
                    Type::Undefined => Type::Never,
                    _ => self.typed_ast.written_binding_type(name.span, ty),
                };
                self.held_temporaries.insert(&name.name, written);
            }
            after_receiver = is_held_receiver(&name.name);
            if is_role(&name.name, super::member_casts::CAST_TEMPORARY) {
                cast = Some((name.name.as_str(), ty));
            }
            if is_role(&name.name, super::assignments::ASSIGNED_TEMPORARY) {
                assigned = Some(name.name.as_str());
            } else if assigned.is_some() && !is_held_receiver(&name.name) {
                held_key = Some(name.name.as_str());
            }
            if is_role(&name.name, super::member_writes::OBJECT_TEMPORARY)
                || is_role(&name.name, super::member_writes::PROPERTY_TEMPORARY)
                || is_role(&name.name, super::chains::CHAIN_TEMPORARY)
            {
                self.held_operands.insert(&name.name, *value);
            }
            self.shaped(ty, "a declaration's type has no shape")?;
            self.type_parameters_in_scope(ty)?;
            // (A dispatch holds a generic value viewed through its bound,
            // whose members it reads.)
            let place = if is_held_receiver(&name.name) {
                Place::Operand
            } else {
                Place::Other
            };
            self.expression_at(*value, None, place)?;
            self.declare(&name.name)?;
        }
        if assigned.is_some() {
            return Err(invalid("an assignment used as a value writes nothing"));
        }
        if destructured {
            return Err(invalid(
                "an assignment pattern used as a value takes nothing apart",
            ));
        }
        Ok(())
    }

    /// Notes what the statement `stmt` of a cast by members (`member_casts`)
    /// tests of its value `held`: where it is a primitive, a function, an array
    /// or a byte array, the value at one type, where it is not of it as it is
    /// held (`held_ty`), then members of it; else the value at another type.
    fn cast_steps(
        &mut self,
        stmt: StmtId,
        (held, held_ty): (&'t str, &'t Type),
    ) -> Result<(), CompilerFailure> {
        let malformed = || invalid("a cast by members runs a statement that tests none");
        let TypedStmtKind::If {
            condition,
            then_block,
            else_block: Some(else_block),
        } = &self.typed_ast.try_stmt(stmt).map_err(arena)?.kind
        else {
            return Err(malformed());
        };
        let takes_functions = self.takes_functions(*condition, held)?;
        let [(value, whole)] = self.tests_of(*else_block)?[..] else {
            return Err(malformed());
        };
        if !self.is_read_of(value, held)? {
            return Err(malformed());
        }
        let mut carried = held_ty;
        let mut members = BTreeMap::new();
        for (position, (value, ty)) in self.tests_of(*then_block)?.into_iter().enumerate() {
            if position == 0 && self.is_read_of(value, held)? {
                carried = ty;
            } else {
                members.insert(self.member_of_held(value, held, carried)?, ty);
            }
        }
        self.tested_steps.insert(
            held,
            super::member_casts::TestedSteps {
                takes_functions,
                carried,
                members,
                whole,
            },
        );
        Ok(())
    }

    /// The values that the statements of the block `block` test, each at a type.
    fn tests_of(&self, block: StmtId) -> Result<Vec<(ExprId, &'t Type)>, CompilerFailure> {
        let malformed = || invalid("a cast by members runs a statement that tests none");
        let TypedStmtKind::Block(tests) = &self.typed_ast.try_stmt(block).map_err(arena)?.kind
        else {
            return Err(malformed());
        };
        let mut tested = Vec::with_capacity(tests.len());
        for test in tests {
            let TypedStmtKind::Expr(test) = &self.typed_ast.try_stmt(*test).map_err(arena)?.kind
            else {
                return Err(malformed());
            };
            match &self.typed_ast.try_expr(*test).map_err(arena)?.kind {
                TypedExprKind::Cast {
                    value,
                    target_ty,
                    check: Some(_),
                } => tested.push((*value, target_ty)),
                _ => return Err(malformed()),
            }
        }
        Ok(tested)
    }

    /// Whether a function passes the test `condition` of the value `held` of a
    /// cast by members, which is one of its kind (`typeof`, `Array.isArray`,
    /// `instanceof Uint8Array`), or one or another.
    fn takes_functions(&self, condition: ExprId, held: &str) -> Result<bool, CompilerFailure> {
        let malformed = || invalid("a cast by members is of values it does not test");
        let mut takes_functions = false;
        let mut next = Some(condition);
        while let Some(condition) = next.take() {
            let mut test = condition;
            if let TypedExprKind::Ternary { cond, then_, else_ } =
                &self.typed_ast.try_expr(condition).map_err(arena)?.kind
            {
                let then_ = &self.typed_ast.try_expr(*then_).map_err(arena)?.kind;
                if !matches!(then_, TypedExprKind::Boolean(true)) {
                    return Err(malformed());
                }
                test = *cond;
                next = Some(*else_);
            }
            let tested = match &self.typed_ast.try_expr(test).map_err(arena)?.kind {
                TypedExprKind::TypeofTag { value, tag } => {
                    match tag {
                        TypeofTagKind::Function => takes_functions = true,
                        TypeofTagKind::String
                        | TypeofTagKind::Number
                        | TypeofTagKind::Boolean
                        | TypeofTagKind::BigInt => {}
                        _ => return Err(malformed()),
                    }
                    *value
                }
                TypedExprKind::InstanceOf {
                    value,
                    class: Type::Uint8Array,
                } => *value,
                TypedExprKind::GenericMethodCall {
                    member: submilli_front_end::Member::Named(member),
                    args,
                    ..
                } if member.name == super::dispatch::IS_ARRAY => match args[..] {
                    [ref value] => value.expr,
                    _ => return Err(malformed()),
                },
                _ => return Err(malformed()),
            };
            if !self.is_read_of(tested, held)? {
                return Err(malformed());
            }
        }
        Ok(takes_functions)
    }

    /// The member of the value `held` of a cast by members, viewed as `carried`,
    /// that `read` reads.
    fn member_of_held(
        &self,
        read: ExprId,
        held: &str,
        carried: &Type,
    ) -> Result<&'t str, CompilerFailure> {
        if let TypedExprKind::FieldAccess { receiver, name, .. } =
            &self.typed_ast.try_expr(read).map_err(arena)?.kind
        {
            let viewed = self.typed_ast.try_expr(*receiver).map_err(arena)?;
            let value = match &viewed.kind {
                TypedExprKind::Cast {
                    value, check: None, ..
                } => *value,
                _ => *receiver,
            };
            if viewed.ty == *carried && self.is_read_of(value, held)? {
                return Ok(name.name.as_str());
            }
        }
        Err(invalid("a cast by members tests no member of its value"))
    }

    /// Whether `read` is a read of the temporary `held`.
    fn is_read_of(&self, read: ExprId, held: &str) -> Result<bool, CompilerFailure> {
        Ok(matches!(
            &self.typed_ast.try_expr(read).map_err(arena)?.kind,
            TypedExprKind::LocalRef { ident, .. } if ident.name == held
        ))
    }

    /// A call of the function `callee` of the tree has a predicate exactly
    /// where the function is a type guard or an assertion. (In a tree with
    /// errors the function may have two bodies, TypeScript's TS2393, the call
    /// be of the one, and the declaration the other's.)
    fn own_predicate(&self, callee: Callee, predicate: bool) -> Result<(), CompilerFailure> {
        if callee.predicate == predicate || self.with_errors {
            Ok(())
        } else if predicate {
            Err(invalid("a call has a type predicate its callee has not"))
        } else {
            Err(invalid(
                "a call of a type guard or an assertion has no type predicate",
            ))
        }
    }

    /// The expression a narrowed read `read` narrows; any other, itself.
    fn unnarrowed<'e>(
        &'e self,
        read: &'e submilli_front_end::TypedExpr,
    ) -> Result<&'e submilli_front_end::TypedExpr, CompilerFailure> {
        match &read.kind {
            TypedExprKind::Narrowed { source, .. } => {
                self.typed_ast.try_expr(*source).map_err(arena)
            }
            _ => Ok(read),
        }
    }

    /// The type of the value `viewed` and the type `target` that the cast
    /// `cast` views it as, each as it is written where the tree lists the
    /// value as a read that may find none (`widened_missing_reads`, which
    /// has the view too, CD-047); `None` where the tree lists one alone.
    fn written_view<'e>(
        &'e self,
        value: ExprId,
        viewed: &'e submilli_front_end::TypedExpr,
        cast: ExprId,
        target: &'e Type,
    ) -> Option<(&'e Type, &'e Type)> {
        let widened = &self.typed_ast.widened_missing_reads;
        match (widened.get(&value), widened.get(&cast)) {
            (Some(whole), Some(view)) => Some((whole, view)),
            (None, None) => Some((&viewed.ty, target)),
            _ => None,
        }
    }

    /// Whether the index `index` of an element read is the key the path's
    /// `step` names: a number's step a number (or a key of its literal
    /// type), a property's a string of its name (or a key of its literal
    /// type, an enum's member), a binding's a read of the binding;
    /// through the key's property name (`ToString`) and an effect before
    /// a number (`EffectThen`). A loop down those wrappers.
    fn index_reads_step(&self, index: ExprId, step: &PathElem) -> Result<bool, CompilerFailure> {
        let mut id = index;
        loop {
            let key = self.typed_ast.try_expr(id).map_err(arena)?;
            match (&key.kind, step) {
                // (The placeholder of a key an error covers, INT-026.)
                (TypedExprKind::Null, _) if key.ty == Type::Error => return Ok(true),
                // (A member that its enum declares twice, TypeScript's TS2300,
                // has the values of both.)
                (
                    TypedExprKind::NumberEnumMember { .. } | TypedExprKind::StringEnumMember { .. },
                    _,
                ) if self.with_errors => return Ok(true),
                (
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        args,
                    },
                    _,
                ) => match args.as_slice() {
                    [arg] => id = *arg,
                    _ => return Ok(false),
                },
                (TypedExprKind::EffectThen { effect, .. }, PathElem::Key(..)) => id = *effect,
                // A write's held key (`member_writes`): its value.
                (TypedExprKind::LocalRef { ident, .. }, _)
                    if self.held_operands.contains_key(ident.name.as_str()) =>
                {
                    match self.held_operands.get(ident.name.as_str()) {
                        Some(value) => id = *value,
                        None => return Ok(false),
                    }
                }
                // A key held by its name (`keyed`'s `#key_n`, INT-031), whose
                // index is the held key's number: the key its declaration
                // holds.
                (TypedExprKind::Sequence { stmts, result }, _) => {
                    let [held] = stmts.as_slice() else {
                        return Ok(false);
                    };
                    match &self.typed_ast.try_stmt(*held).map_err(arena)?.kind {
                        TypedStmtKind::Const { name, value, .. }
                            if is_role(&name.name, super::dispatch::KEY_TEMPORARY)
                                && self.indexes_by_held_key(*result, &name.name)? =>
                        {
                            id = *value;
                        }
                        _ => return Ok(false),
                    }
                }
                (_, PathElem::Index(LiteralValue::Number(number))) => {
                    // A string that is the number's name is the same key
                    // (`r["1"]` of a value read by name, TypeScript's
                    // `isNumericLiteralName`).
                    let name = number_name(number.0);
                    if is_named_constant(key) {
                        return Ok(true);
                    }
                    return Ok(match &key.kind {
                        TypedExprKind::Number(value) => *value == number.0,
                        TypedExprKind::NumberEnumMember { value, .. } => *value == number.0,
                        TypedExprKind::String(value)
                        | TypedExprKind::StringEnumMember { value, .. } => *value == name,
                        _ => match key.ty.peel() {
                            Type::NumberLiteral(value) => *value == *number,
                            Type::StringLiteral(value) => *value == name,
                            _ => false,
                        },
                    });
                }
                (_, PathElem::Field(field)) => {
                    if is_named_constant(key) {
                        return Ok(true);
                    }
                    return Ok(match &key.kind {
                        TypedExprKind::String(value) => value == field,
                        TypedExprKind::StringEnumMember { value, .. } => value == field,
                        _ => matches!(key.ty.peel(), Type::StringLiteral(value) if value == field),
                    });
                }
                (_, PathElem::Key(binding, _)) => {
                    return Ok(match (&key.kind, binding) {
                        (TypedExprKind::LocalRef { ident, .. }, BindingId::Local { name, .. }) => {
                            ident.name == *name
                        }
                        (TypedExprKind::GlobalRef { mangled, .. }, BindingId::Global(root)) => {
                            mangled == root
                        }
                        (
                            TypedExprKind::Narrowed { path, .. }
                            | TypedExprKind::LocalNarrowRef { path, .. },
                            _,
                        ) => path.chain.is_empty() && path.root == *binding,
                        _ => false,
                    });
                }
                (_, PathElem::Index(_)) => return Ok(false),
            }
        }
    }

    /// Whether `result`, a `#key_n` sequence's, is the index of the key its
    /// temporary `name` holds: `ToString(+name) === name ? +name : NaN`'s
    /// number (`keyed`).
    fn indexes_by_held_key(&self, result: ExprId, name: &str) -> Result<bool, CompilerFailure> {
        let TypedExprKind::Ternary { then_, .. } =
            &self.typed_ast.try_expr(result).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        let TypedExprKind::Unary {
            op: submilli_front_end::UnOp::Pos,
            operand,
        } = &self.typed_ast.try_expr(*then_).map_err(arena)?.kind
        else {
            return Ok(false);
        };
        Ok(matches!(
            &self.typed_ast.try_expr(*operand).map_err(arena)?.kind,
            TypedExprKind::LocalRef { ident, .. } if ident.name == name
        ))
    }

    /// Whether the index `index` of a dispatched element reads the held key
    /// `name`: the temporary, its name (`ToString`), or its number by its
    /// name (a `#key_n` sequence that holds it).
    fn reads_held(&self, index: ExprId, name: &str) -> Result<bool, CompilerFailure> {
        let mut id = index;
        loop {
            match &self.typed_ast.try_expr(id).map_err(arena)?.kind {
                TypedExprKind::LocalRef { ident, .. } => return Ok(ident.name == name),
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    args,
                } => match args.as_slice() {
                    [arg] => id = *arg,
                    _ => return Ok(false),
                },
                TypedExprKind::Sequence { stmts, .. } => {
                    let [held] = stmts.as_slice() else {
                        return Ok(false);
                    };
                    let TypedStmtKind::Const { value, .. } =
                        &self.typed_ast.try_stmt(*held).map_err(arena)?.kind
                    else {
                        return Ok(false);
                    };
                    id = *value;
                }
                _ => return Ok(false),
            }
        }
    }

    /// What a dispatch's chain `id` reads: its last branch's (each
    /// `Ternary`'s `else` down the chain), a loop.
    fn dispatched_read(&self, id: ExprId) -> Result<Dispatched, CompilerFailure> {
        let mut id = id;
        loop {
            match &self.typed_ast.try_expr(id).map_err(arena)?.kind {
                TypedExprKind::Ternary { else_, .. } => id = *else_,
                TypedExprKind::FieldAccess { name, .. }
                | TypedExprKind::InterfacePropertyAccess { name, .. } => {
                    return Ok(Dispatched::Member(name.name.clone()));
                }
                TypedExprKind::IndexAccess { index, .. } => {
                    return Ok(Dispatched::Element(*index));
                }
                _ => return Ok(Dispatched::Other),
            }
        }
    }

    /// Whether the statements `stmts` of a dispatched read hold no key to
    /// index by: the held receiver alone, or with its key run for its
    /// effect (`dispatch`' `holding_key`).
    fn holds_no_key(&self, stmts: &[StmtId]) -> Result<bool, CompilerFailure> {
        Ok(match stmts {
            [_] => true,
            [_, key] => matches!(
                self.typed_ast.try_stmt(*key).map_err(arena)?.kind,
                TypedStmtKind::Expr(_)
            ),
            _ => false,
        })
    }

    /// The value `stmts` and `result` of a sequence hold, where they are a
    /// receiver held while its key runs (`dispatch`'s `held_key`,
    /// INT-031): a held receiver's declaration, the key's statement, and
    /// the read of the held receiver.
    fn held_for_key(
        &self,
        stmts: &[StmtId],
        result: ExprId,
    ) -> Result<Option<ExprId>, CompilerFailure> {
        let [held, key] = stmts else {
            return Ok(None);
        };
        let TypedStmtKind::Const { name, value, .. } =
            &self.typed_ast.try_stmt(*held).map_err(arena)?.kind
        else {
            return Ok(None);
        };
        if !is_held_receiver(&name.name)
            || !matches!(
                self.typed_ast.try_stmt(*key).map_err(arena)?.kind,
                TypedStmtKind::Expr(_)
            )
        {
            return Ok(None);
        }
        Ok(
            match &self.typed_ast.try_expr(result).map_err(arena)?.kind {
                TypedExprKind::LocalRef { ident, .. } if ident.name == name.name => Some(*value),
                _ => None,
            },
        )
    }

    /// The value `stmts` and `result` of a sequence hold, where they are a
    /// value TypeScript rules out read at another type (`ruled_out`'s
    /// `held_at`): its temporary's declaration, and the read of it.
    fn held_ruled_out(
        &self,
        stmts: &[StmtId],
        result: ExprId,
    ) -> Result<Option<ExprId>, CompilerFailure> {
        let [held] = stmts else {
            return Ok(None);
        };
        let held = &self.typed_ast.try_stmt(*held).map_err(arena)?.kind;
        let read = &self.typed_ast.try_expr(result).map_err(arena)?.kind;
        Ok(match (held, read) {
            (TypedStmtKind::Const { name, value, .. }, TypedExprKind::LocalRef { ident, .. })
                if ident.name == name.name
                    && is_role(&name.name, super::ruled_out::ANY_TEMPORARY) =>
            {
                Some(*value)
            }
            _ => None,
        })
    }

    /// The body of the alias of the tree that `ty` names at the alias's own
    /// type parameters, as a synthesized alias is named (D-1857).
    fn alias_body(&self, ty: &Type) -> Option<&'t Type> {
        let (Type::AliasRef { mangled, args, .. } | Type::Alias { mangled, args, .. }) = ty else {
            return None;
        };
        let alias = self.declared_aliases.get(mangled)?;
        super::one_type::is_at_own_parameters(&alias.generics.names, args).then_some(&alias.ty)
    }

    /// [`is_present_view`] of a view that writes out an alias which the held
    /// value's type names, at any depth, or the other way round.
    fn is_present_view_by_aliases(&self, whole: &Type, part: &Type) -> bool {
        fn members(ty: &Type) -> Vec<&Type> {
            match unlabeled(ty) {
                Type::Union(members) => members.iter().collect(),
                other => vec![other],
            }
        }
        let mut compared: Vec<&Type> = members(whole)
            .into_iter()
            .filter(|member| !matches!(member.peel(), Type::Undefined | Type::Null | Type::Void))
            .collect();
        let held = compared.len();
        compared.extend(members(part));
        let classes = super::one_type::classes(&compared, &|ty| self.alias_body(ty));
        let present: BTreeSet<usize> = classes.iter().take(held).copied().collect();
        classes
            .iter()
            .skip(held)
            .all(|class| present.contains(class))
    }

    /// Whether the read `id` reads the reference `path` (INT-006,
    /// INT-030): the last step of its chain is the read's own (a field by
    /// its name or a number's, an element by any key), the one before it
    /// its receiver's, and so on down to a read of the root (through a
    /// receiver's view by its bound and `!`), or to a narrowed read of the
    /// path's start. The walk is a loop down the receivers.
    fn reads_path(&self, id: ExprId, path: &ReferencePath) -> Result<bool, CompilerFailure> {
        let mut rest = path.chain.len();
        let mut id = id;
        // What the chains the walk goes into hold: the read is compared
        // before it is visited, so `held_operands` has none of them yet.
        let mut chain_values: BTreeMap<&str, ExprId> = BTreeMap::new();
        loop {
            let read = self.typed_ast.try_expr(id).map_err(arena)?;
            let step = rest.checked_sub(1).and_then(|last| path.chain.get(last));
            // A receiver held while its key runs (`held_key`, INT-031).
            let held = match &read.kind {
                TypedExprKind::Sequence { stmts, result } => {
                    match self.held_ruled_out(stmts, *result)? {
                        Some(value) => Some(value),
                        None => self.held_for_key(stmts, *result)?,
                    }
                }
                _ => None,
            };
            match (&read.kind, step) {
                (TypedExprKind::Cast { value, .. } | TypedExprKind::NonNullAssert { value }, _) => {
                    id = *value
                }
                (
                    TypedExprKind::FieldAccess { receiver, name, .. }
                    | TypedExprKind::InterfacePropertyAccess { receiver, name, .. },
                    Some(step),
                ) => {
                    let named = match step {
                        PathElem::Field(field) => *field == name.name,
                        // A number's name (`t["0"]`, read as a field).
                        PathElem::Index(LiteralValue::Number(number)) => {
                            name.name == number_name(number.0)
                        }
                        PathElem::Index(_) | PathElem::Key(..) => false,
                    };
                    if !named {
                        return Ok(false);
                    }
                    rest = rest.saturating_sub(1);
                    id = *receiver;
                }
                (TypedExprKind::IndexAccess { receiver, index }, Some(step)) => {
                    if !self.index_reads_step(*index, step)? {
                        return Ok(false);
                    }
                    rest = rest.saturating_sub(1);
                    id = *receiver;
                }
                // An optional chain's held form (`chains`, INT-062): the
                // rest of the chain, which reads the held value.
                (TypedExprKind::Sequence { stmts, result }, _)
                    if self.chain_form(stmts, *result, &read.ty)?.is_some() =>
                {
                    for stmt in stmts {
                        if let TypedStmtKind::Const { name, value, .. } =
                            &self.typed_ast.try_stmt(*stmt).map_err(arena)?.kind
                        {
                            chain_values.insert(&name.name, *value);
                        }
                    }
                    match &self.typed_ast.try_expr(*result).map_err(arena)?.kind {
                        TypedExprKind::Ternary { else_, .. } => id = *else_,
                        _ => return Ok(false),
                    }
                }
                // A `?.` of a variable read again (`chains`' named form,
                // D-816): the rest of the chain, which reads the variable
                // narrowed, at the chain's span, beside the `undefined` the
                // chain gives where the `?.` finds none. (A conditional the
                // source wrote has an `else` of its own span.)
                (TypedExprKind::Ternary { then_, else_, .. }, _)
                    if self.at_span(*else_, read.span)? && self.is_undefined(*then_)? =>
                {
                    id = *else_;
                }
                // A receiver held while its key runs (`held_key`,
                // INT-031): the held value, at the same step; so of a value TypeScript
                // rules out (`ruled_out`'s `held_at`).
                (TypedExprKind::Sequence { .. }, _) if held.is_some() => {
                    if let Some(value) = held {
                        id = value;
                    }
                }
                // A read decided by the value (`dispatch`): the member of
                // the receiver it holds first, or its element by the key it
                // holds next (`keyed`, INT-031).
                // (A number's step is the field of its name, `x[0]`'s.)
                (TypedExprKind::Sequence { stmts, result }, Some(step)) => {
                    let named = match step {
                        PathElem::Field(field) => Some(field.clone()),
                        PathElem::Index(LiteralValue::Number(number)) => {
                            Some(number_name(number.0))
                        }
                        PathElem::Index(_) | PathElem::Key(..) => None,
                    };
                    let reads = match self.dispatched_read(*result)? {
                        Dispatched::Member(name) => named.as_deref() == Some(name.as_str()),
                        // An array's element at the array index the step
                        // names, read by index on its group's view
                        // (`dispatch`' `Reading::Element`, I-467): of a
                        // receiver held alone, or beside its key's effect,
                        // no key held to index by.
                        Dispatched::Element(index)
                            if self.holds_no_key(stmts)?
                                && matches!(
                                    &self.typed_ast.try_expr(index).map_err(arena)?.kind,
                                    TypedExprKind::Number(number)
                                        if named.as_deref() == Some(number_name(*number).as_str())
                                ) =>
                        {
                            true
                        }
                        Dispatched::Element(index) => match stmts.get(1) {
                            Some(key) => {
                                match &self.typed_ast.try_stmt(*key).map_err(arena)?.kind {
                                    TypedStmtKind::Const { name, value, .. }
                                        if is_role(
                                            &name.name,
                                            super::dispatch::ARGUMENT_TEMPORARY,
                                        ) && self.reads_held(index, &name.name)? =>
                                    {
                                        self.index_reads_step(*value, step)?
                                    }
                                    _ => false,
                                }
                            }
                            None => false,
                        },
                        Dispatched::Other => false,
                    };
                    if !reads {
                        return Ok(false);
                    }
                    let held = match stmts.first() {
                        Some(first) => &self.typed_ast.try_stmt(*first).map_err(arena)?.kind,
                        None => return Ok(false),
                    };
                    let TypedStmtKind::Const { name, value, .. } = held else {
                        return Ok(false);
                    };
                    if !is_held_receiver(&name.name) {
                        return Ok(false);
                    }
                    rest = rest.saturating_sub(1);
                    id = *value;
                }
                // An optional chain's narrowed held value (`chains`): the
                // value it holds.
                (TypedExprKind::Narrowed { source, .. }, _)
                    if self.reads_chain_value(*source)? =>
                {
                    id = *source;
                }
                (
                    TypedExprKind::Narrowed { path: start, .. }
                    | TypedExprKind::LocalNarrowRef { path: start, .. },
                    _,
                ) => {
                    return Ok(start.root == path.root
                        && path.chain.get(..rest) == Some(start.chain.as_slice()));
                }
                // The reference a narrowed read of a held value names
                // (`chains`' `#chain_n`).
                (TypedExprKind::LocalRef { ident, .. }, None) if matches!(&path.root, BindingId::Local { name, .. } if *name == ident.name) =>
                {
                    return Ok(true);
                }
                // A held read (`narrowing`'s `narrow_held`), narrowed as
                // the property or element of the script it holds the value
                // of: its last step is the held read's own, of any form.
                (TypedExprKind::LocalRef { ident, .. }, Some(_))
                    if rest == path.chain.len()
                        && is_role(&ident.name, super::narrowing::NARROWED_TEMPORARY) =>
                {
                    return Ok(true);
                }
                // A chain's held value or receiver: what its declaration, which
                // the walk went by, holds (`(vs[i]?.t).v`).
                (TypedExprKind::LocalRef { ident, .. }, _)
                    if chain_values.contains_key(ident.name.as_str()) =>
                {
                    match chain_values.get(ident.name.as_str()) {
                        Some(value) => id = *value,
                        None => return Ok(false),
                    }
                }
                // A write's held receiver (`member_writes`): its value.
                (TypedExprKind::LocalRef { ident, .. }, _)
                    if self.held_operands.contains_key(ident.name.as_str()) =>
                {
                    if let Some(value) = self.held_operands.get(ident.name.as_str()) {
                        id = *value;
                    }
                }
                (TypedExprKind::LocalRef { ident, .. }, None) => {
                    return Ok(
                        matches!(&path.root, BindingId::Local { name, .. } if *name == ident.name),
                    );
                }
                (TypedExprKind::GlobalRef { mangled, .. }, None) => {
                    return Ok(matches!(&path.root, BindingId::Global(root) if root == mangled));
                }
                (TypedExprKind::This, None) => return Ok(path.root == BindingId::This),
                _ => return Ok(false),
            }
        }
    }

    /// Whether `id` is `undefined`, a chain's value where its `?.` finds
    /// none, the only one a narrowed read through the named form reaches
    /// (`lowering_chains`' `a_narrowed_read_through_…`, an asserted chain's
    /// among them): `true` is a `delete`'s value, never a receiver, and a
    /// read that may miss is never read again (D-816).
    fn is_undefined(&self, id: ExprId) -> Result<bool, CompilerFailure> {
        Ok(matches!(
            self.typed_ast.try_expr(id).map_err(arena)?.kind,
            TypedExprKind::Undefined
        ))
    }

    /// Whether the expression `id` is at `span`.
    fn at_span(&self, id: ExprId, span: Span) -> Result<bool, CompilerFailure> {
        Ok(self.typed_ast.try_expr(id).map_err(arena)?.span == span)
    }

    /// Whether `id` is a read of an optional chain's held value
    /// (`chains`' `#chain_n`).
    fn reads_chain_value(&self, id: ExprId) -> Result<bool, CompilerFailure> {
        Ok(matches!(
            &self.typed_ast.try_expr(id).map_err(arena)?.kind,
            TypedExprKind::LocalRef { ident, .. }
                if is_role(&ident.name, super::chains::CHAIN_TEMPORARY)
        ))
    }

    /// The field `name` of the value `receiver` is one its object type
    /// declares or one an index signature of it reads by name (INT-019),
    /// or a property the lowering read as a field of an interface.
    fn field_of(&self, receiver: ExprId, name: &str) -> Result<(), CompilerFailure> {
        let receiver = self.typed_ast.try_expr(receiver).map_err(arena)?;
        // A class's instance refined by an object type (a value of `this &
        // { extra?: number }`, I-341), or by several parts of no class
        // (I-450, `refined_class`): a property of the class, or of the
        // refinement (below).
        if let Some(mangled) = super::generic_classes::refined_class(&receiver.ty)
            && self.class_declares(mangled, name)
        {
            return Ok(());
        }
        match receiver.ty.peel() {
            // (A placeholder's, which an error covers, INT-026.)
            Type::Error => Ok(()),
            Type::Object {
                fields,
                index,
                more_indexes,
            } => {
                if fields.contains_key(name) || index.is_some() || !more_indexes.is_empty() {
                    Ok(())
                } else {
                    Err(invalid(
                        "a field read names no property of its receiver's type",
                    ))
                }
            }
            // An intersection's property is a part's (`string[] & {
            // extra: number }`, the object's `extra`).
            Type::Intersection(parts)
                if parts.iter().any(|part| {
                    matches!(
                        part.peel(),
                        Type::Object { fields, index, more_indexes }
                            if fields.contains_key(name) || index.is_some() || !more_indexes.is_empty()
                    )
                }) =>
            {
                Ok(())
            }
            // A function holds no property by name: its member is
            // `Function`'s `length`, read by its getter (INT-053, D-355).
            Type::Function { .. } => Err(invalid(
                "a field read names no property of its receiver's type",
            )),
            // A class's instance: a property of the class of the tree, or
            // one of the global scope's class read (`classes`).
            Type::ClassRef { mangled, .. } => {
                if self.class_declares(mangled, name) {
                    Ok(())
                } else {
                    Err(invalid("a field read names no property of its receiver's class"))
                }
            }
            _ => self.field(name),
        }
    }

    /// The field `name` that a `delete` removes from the value `receiver`
    /// is declared optional where the receiver is of an object type (the
    /// contract's condition of `DeleteField`; of an interface, a union or
    /// a type parameter's value, a generic intersection's too, whose
    /// refinement may name only the object part while the bound declares
    /// the field, the checker's symbol was asked).
    fn deleted_field_of(&self, receiver: ExprId, name: &str) -> Result<(), CompilerFailure> {
        let receiver = self.typed_ast.try_expr(receiver).map_err(arena)?;
        if is_generic_value(&receiver.ty) {
            return Ok(());
        }
        match receiver.ty.peel() {
            Type::Object { fields, .. }
                if !fields.get(name).is_some_and(|field| field.optional) =>
            {
                Err(invalid(
                    "a `delete` of no optional field of its receiver's type",
                ))
            }
            _ => Ok(()),
        }
    }

    /// The value `receiver` is read and written by an element
    /// (`elements::indexing`), at `index`: by its index, a number (or the
    /// placeholder of what an error covers); by name, a string.
    fn indexed(
        &self,
        receiver: ExprId,
        index: ExprId,
        element: &Type,
    ) -> Result<(), CompilerFailure> {
        let receiver = self.typed_ast.try_expr(receiver).map_err(arena)?;
        let index = self.typed_ast.try_expr(index).map_err(arena)?;
        let keyed = |accepts: fn(&Type) -> bool| match index.ty.peel() {
            Type::Union(members) => members.iter().all(accepts),
            other => accepts(other),
        };
        // A class's instance by a key of a type parameter (row
        // `class-generic-key`, `generic_classes`): by the key's name, of
        // the element's generic type (`C[K]`, with `undefined` as a step of
        // an optional chain reads it), upstream's `indexes_by_name`.
        let indexing = element_indexing(&receiver.ty, element);
        let fits = match indexing {
            Some(super::elements::Indexing::ByElement) => keyed(|ty| {
                matches!(
                    ty.peel(),
                    Type::Number
                        | Type::NumberLiteral(_)
                        | Type::NumberEnum { .. }
                        | Type::Never
                        | Type::Error
                )
            }),
            Some(super::elements::Indexing::ByName) => keyed(|ty| {
                matches!(
                    ty.peel(),
                    Type::String
                        | Type::StringLiteral(_)
                        | Type::TemplateLiteral { .. }
                        | Type::StringEnum { .. }
                        | Type::Error
                )
            }),
            None => return Err(invalid("an element read of a value no element is read of")),
        };
        // (A key that an error covers has the type it is written with: `a
        // satisfies Unknown`.)
        if fits || self.with_errors {
            Ok(())
        } else {
            Err(invalid(
                "an element's index is not of the kind its receiver reads",
            ))
        }
    }

    /// The object literal of the type `ty`, of `members` and `fields`, is
    /// in a form the lowering produces (`literals`): with a computed key,
    /// of no fields; else of an object type, one field origin per field
    /// of it in its order, each from a value the literal holds or from
    /// one of its spreads.
    fn object_literal(
        &self,
        ty: &Type,
        members: &[TypedObjectMember],
        fields: &[TypedObjectFieldOrigin],
    ) -> Result<(), CompilerFailure> {
        if members
            .iter()
            .any(|member| matches!(member, TypedObjectMember::Computed { .. }))
        {
            if !fields.is_empty() {
                return Err(invalid("an object literal of a computed key has fields"));
            }
            if !matches!(ty.peel(), Type::Object { .. }) {
                return Err(invalid("an object literal is of no object type"));
            }
            return Ok(());
        }
        let Type::Object {
            fields: declared, ..
        } = ty.peel()
        else {
            return Err(invalid("an object literal is of no object type"));
        };
        if declared.len() != fields.len()
            || declared
                .iter()
                .zip(fields)
                .any(|((name, declared), field)| {
                    *name != field.name.name
                        || declared.ty != field.ty
                        || declared.optional != field.optional
                })
        {
            return Err(invalid(
                "an object literal's fields are not its type's fields",
            ));
        }
        // The values the literal holds: a member's, or the one value of a
        // property's own source in a literal with a spread (a one-field
        // literal at its value's span, which no written literal is).
        let mut values = BTreeSet::new();
        let mut spreads = 0usize;
        for member in members {
            match member {
                TypedObjectMember::Value(value) => {
                    values.insert(*value);
                }
                TypedObjectMember::Spread { source, .. } => {
                    let source = self.typed_ast.try_expr(*source).map_err(arena)?;
                    match &source.kind {
                        TypedExprKind::ObjectLiteral { members: inner, .. }
                            if matches!(
                                inner.as_slice(),
                                [TypedObjectMember::Value(value)]
                                    if self.typed_ast.try_expr(*value).map_err(arena)?.span == source.span
                            ) =>
                        {
                            values.extend(inner.iter().map(|member| member.expr_id()));
                        }
                        _ => spreads = spreads.saturating_add(1),
                    }
                }
                TypedObjectMember::Computed { .. } => {}
            }
        }
        for field in fields {
            let mut next = Some(&field.source);
            while let Some(source) = next {
                next = match source {
                    TypedObjectFieldSource::Literal(value)
                    | TypedObjectFieldSource::Absent(value) => {
                        if !values.contains(value) {
                            return Err(invalid(
                                "an object literal's field is of no value it holds",
                            ));
                        }
                        // The value is held at its field's type (INT-050's
                        // review, round 5).
                        self.converted_into(&field.ty, [*value])?;
                        None
                    }
                    TypedObjectFieldSource::Spread {
                        source_index,
                        fallback,
                        ..
                    } => {
                        if *source_index >= spreads {
                            return Err(invalid(
                                "an object literal's field is of no spread it holds",
                            ));
                        }
                        fallback.as_deref()
                    }
                };
            }
        }
        Ok(())
    }

    /// Whether a call of `params` arguments has a predicate, `predicate`,
    /// which names one of its parameters or its receiver and asserts a
    /// type whose type
    /// parameters are in scope.
    fn predicate(
        &mut self,
        predicate: Option<&'t TypePredicate>,
        params: usize,
    ) -> Result<bool, CompilerFailure> {
        let Some(predicate) = predicate else {
            return Ok(false);
        };
        if !names_its_subject(predicate, params) {
            return Err(invalid("a call's type predicate names no parameter"));
        }
        self.type_parameters_in_scope(&predicate.asserted_type)?;
        Ok(true)
    }

    /// What the method or signature `member` of the interface `iface`
    /// takes.
    fn method(
        &self,
        iface: &MangledName,
        member: &Member,
    ) -> Result<&'t BTreeSet<Arity>, CompilerFailure> {
        self.externals
            .methods
            .get(&(iface.clone(), MethodKey::from(member.key())))
            .ok_or_else(|| invalid("a method call names no method of the global scope"))
    }
}

/// Whether `ty` is what a rest parameter holds: an array (readonly, or
/// through an alias), or a tuple (INT-044).
fn rest_holds(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Array(_) | Type::Tuple(_))
}

/// The types the members (or parts) of the rest parameter's type `rest`
/// declare at the position `position` of its packed arguments, each a
/// union's member apart (a set: a union of many members, a template
/// literal's, is searched in logarithmic time per part), and whether one
/// may leave it out (`undefined`): a tuple's element there, or of a
/// variadic tuple past its fixed prefix (`[string, ...U, boolean]`), what
/// a read there gives (`U[number] | boolean`, INT-091); an array's
/// element.
pub(super) fn declared_slot_parts(rest: &Type, position: usize) -> (BTreeSet<Type>, bool) {
    let mut allowed: BTreeSet<Type> = BTreeSet::new();
    let mut undefined = false;
    let mut add = |ty: &Type| match ty.peel() {
        Type::Union(members) => allowed.extend(members.iter().map(Type::peel).cloned()),
        other => {
            allowed.insert(other.clone());
        }
    };
    for slot in packing_slots(rest) {
        match slot.peel() {
            Type::Tuple(member) if member.is_variadic() => {
                if let Some(at) = member.element_at(position) {
                    add(&at);
                }
                undefined = undefined || member.is_optional_prefix(position);
            }
            Type::Tuple(member) => {
                if let Some(at) = member.elements.get(position) {
                    add(at);
                }
                undefined = undefined || position >= member.required_len();
            }
            Type::Array(at) => add(at),
            _ => {}
        }
    }
    (allowed, undefined)
}

/// Whether `element` is the declared slot at `position` of a rest
/// parameter of the union `rest` (`calls`' `declared_view_packing`, the
/// pin's `getTypeAtPosition`): each of its union's parts an element of a
/// member there (of an array member, its element), or `undefined` where a
/// member may have none (past its required elements).
pub(super) fn is_declared_slot(rest: &Type, position: usize, element: &Type) -> bool {
    fn parts(ty: &Type) -> Vec<&Type> {
        match ty.peel() {
            Type::Union(members) => members.iter().map(Type::peel).collect(),
            other => vec![other],
        }
    }
    let (allowed, undefined) = declared_slot_parts(rest, position);
    let allowed: BTreeSet<&Type> = allowed.iter().collect();
    let element = parts(element);
    let held = |part: &&Type| allowed.contains(part) || (undefined && **part == Type::Undefined);
    if element.iter().all(held) {
        return true;
    }
    // (A slot's union folds as the contract's union does: `true | false`
    // is `boolean`, every member of an enum the enum.)
    let mut members: Vec<Type> = allowed.iter().map(|part| (*part).clone()).collect();
    if undefined {
        members.push(Type::Undefined);
    }
    let folded = Type::union(members);
    let folded: BTreeSet<&Type> = parts(&folded).into_iter().collect();
    element
        .iter()
        .all(|part| held(part) || folded.contains(part))
}

/// The array or tuple type `ty` without its outer `readonly`, which an array
/// literal in a constant context has (I-607); any other type as it is.
fn mutable_form(ty: &Type) -> &Type {
    match ty {
        Type::Readonly(mutable) => mutable,
        ty => ty,
    }
}

/// Whether `viewed` is what a call views as its rest parameter's union
/// (`spreads`' `Packing::Viewed`, `Packing::ViewedArray`): a tuple or an
/// array literal of a tuple's type, an array literal of `unknown` elements
/// with a spread, or the tail (`slice`) of the array of a call's arguments
/// of either type (I-250, I-409, D-479, D-485).
fn is_packed_view(typed_ast: &TypedAst, viewed: &submilli_front_end::typed_ast::TypedExpr) -> bool {
    let unknown_array =
        |ty: &Type| matches!(ty, Type::Array(element) if **element == Type::Unknown);
    match &viewed.kind {
        TypedExprKind::TupleLiteral { .. } => matches!(viewed.ty, Type::Tuple(_)),
        TypedExprKind::ArrayLiteral {
            elements,
            element_ty,
        } => {
            matches!(viewed.ty, Type::Tuple(_))
                || (unknown_array(&viewed.ty)
                    && *element_ty == Type::Unknown
                    && elements
                        .iter()
                        .any(|element| matches!(element, TypedArrayElement::Spread(_))))
        }
        TypedExprKind::MethodCall { receiver, .. } => {
            typed_ast.tuple_call_spread_sources.contains(receiver)
                && (matches!(viewed.ty, Type::Tuple(_)) || unknown_array(&viewed.ty))
        }
        _ => false,
    }
}

/// Whether the types `written` of a call's written arguments packed for a
/// rest parameter of the tuple `declared` are its positions' (the
/// lowering's `written_slots`): its first ones, as many as are written
/// and no fewer than a call of it writes (`required_arguments`); of a variadic tuple (`[string, ...U,
/// boolean]`, INT-091), its prefix's first and its suffix's last, any
/// between them the arguments' own (the variadic element's, which the
/// checker held to the instance).
pub(super) fn fills_declared_tuple(declared: &TupleType, written: &[Type]) -> bool {
    if written.len() < super::spreads::required_arguments(declared) {
        return false;
    }
    if !declared.is_variadic() {
        return declared.elements.starts_with(written);
    }
    let prefix = declared.fixed_prefix_len();
    let (Some(fixed), Some(suffix)) = (
        declared.elements.get(..prefix),
        declared.elements.get(prefix..),
    ) else {
        return false;
    };
    let leading = written.len().min(prefix);
    match (written.get(..leading), fixed.get(..leading)) {
        (Some(written_prefix), Some(fixed_prefix)) => {
            written_prefix == fixed_prefix
                && written.len() >= leading.saturating_add(suffix.len())
                && written.ends_with(suffix)
        }
        _ => false,
    }
}

/// The slots a rest parameter of the type `rest` packs its arguments as
/// (I-250, D-456, D-479): an array's or a tuple's type itself; of an
/// intersection its parts of one; of a union each member that is one, and
/// of each member that is an intersection its parts of one.
pub(super) fn packing_slots(rest: &Type) -> Vec<&Type> {
    fn parts(ty: &Type) -> Vec<&Type> {
        match ty.peel() {
            Type::Intersection(parts) => parts
                .iter()
                .map(Type::peel)
                .filter(|part| rest_holds(part))
                .collect(),
            other => vec![other],
        }
    }
    match rest.peel() {
        Type::Union(members) => members.iter().flat_map(parts).collect(),
        _ => parts(rest),
    }
}

/// Whether the parameter `param` is initialized in its function's
/// prologue: a defaulted one, and a pattern's (`#pattern_<n>`, INT-057),
/// whose pattern is taken apart there.
fn initializes_in_prologue(param: &TypedParam) -> bool {
    param.default.is_some() || super::patterns::is_pattern_temporary(&param.name.name)
}

/// The parameters `params` of a function or a closure, as the lowering
/// writes them (`parameters`, INT-037): none boxed (the capture pass's); a
/// rest parameter last, of an array or a tuple ([`rest_holds`], INT-044)
/// or a type parameter's type, which a call instantiates with one
/// (INT-050),
/// neither optional nor defaulted; an optional one's slot holding
/// `undefined` (or `unknown`); a default only `undefined`'s, of an
/// optional parameter, which its function's prologue replaces.
fn parameters(params: &[TypedParam]) -> Result<(), CompilerFailure> {
    if writes_parameters(params) {
        Ok(())
    } else {
        Err(invalid("a parameter the lowering does not write"))
    }
}

/// Whether the parameters `params` are of the form [`parameters`] holds
/// a function to (the lowering's adapters ask it before writing one,
/// `function_values`' `virtual_value`).
pub(super) fn writes_parameters(params: &[TypedParam]) -> bool {
    let last = params.len().saturating_sub(1);
    params.iter().enumerate().all(|(index, param)| {
        // (An optional or defaulted rest parameter holds no `undefined`
        // in its array: the checks below find it.)
        let rest_fits = !param.rest
            || (index == last
                && (rest_holds(&param.ty)
                    || super::calls::is_generic_rest(&param.ty)
                    || super::calls::is_member_rest(&param.ty)));
        // An optional slot may hold `undefined` (`unknown` takes it in:
        // `unknown | undefined` is it, and so does the error type of a
        // declaration the checker could not resolve, `d?: Nope`, a
        // program with errors, INT-026). Not `parameters::holds_undefined`,
        // which asks whether the slot less `undefined` is another type.
        let holds_undefined = !param.optional
            || matches!(
                param.ty.peel(),
                Type::Undefined | Type::Unknown | Type::Error
            )
            || matches!(param.ty.peel(), Type::Union(members) if members.contains(&Type::Undefined));
        let default_fits = match &param.default {
            None => true,
            Some(default) => {
                param.optional && *default == submilli_front_end::DefaultValue::Undefined
            }
        };
        !param.boxed && rest_fits && holds_undefined && default_fits
    })
}

/// How many of the fixed parameters `params` a call may leave out: the
/// optional ones at the end, before a rest parameter (a function type's
/// `optional`).
fn omittable_count(params: &[TypedParam]) -> usize {
    params
        .iter()
        .rev()
        .skip_while(|param| param.rest)
        .take_while(|param| param.optional)
        .count()
}

/// Whether `predicate`, of a function of `params` parameters that returns
/// `return_type`, names one of them, and the function returns what its
/// kind does: a guard a `boolean`, an assertion nothing.
fn predicate_fits(predicate: &TypePredicate, params: usize, return_type: &Type) -> bool {
    let returns = match predicate.kind {
        PredicateKind::Guard => Type::Boolean,
        PredicateKind::Asserts | PredicateKind::AssertsTruthy => Type::Void,
    };
    names_its_subject(predicate, params) && *return_type.peel() == returns
}

/// Whether `predicate` of a function of `params` parameters names its
/// subject: one of the parameters, or the receiver (`this`, CD-037, whose
/// `parameter_index` the contract ignores).
fn names_its_subject(predicate: &TypePredicate, params: usize) -> bool {
    predicate.subject.is_this()
        || usize::try_from(predicate.parameter_index).is_ok_and(|index| index < params)
}

/// The cast of a call's result that comes back in the erased slot,
/// `return_cast`, is to the call's type `ty`.
fn result_cast(return_cast: Option<&Type>, ty: &Type) -> Result<(), CompilerFailure> {
    match return_cast {
        Some(cast) if cast != ty => Err(invalid("a result cast is not to the call's type")),
        _ => Ok(()),
    }
}

/// Marks the node `index` of a walk reached, which must be the first time.
fn once(seen: &mut [bool], index: u32) -> Result<(), CompilerFailure> {
    let slot = usize::try_from(index)
        .ok()
        .and_then(|index| seen.get_mut(index))
        .ok_or_else(|| invalid("a node is outside its arena"))?;
    if *slot {
        return Err(invalid("a node has two parents"));
    }
    *slot = true;
    Ok(())
}

/// A member named by a string: a call of the elements of a call's rest
/// arguments is of no private name.
fn no_private_name(private_name: Option<&MangledName>) -> Result<(), CompilerFailure> {
    match private_name {
        None => Ok(()),
        Some(_) => Err(invalid("a private name, which the lowering does not write")),
    }
}

fn invalid(defect: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: the typed AST is invalid: {defect}"),
    }
}

fn arena(error: submilli_front_end::arena::ArenaError) -> CompilerFailure {
    error.into_compiler_failure(CompilerStage::Infer)
}

/// Whether `ty` is the object type `{}`, of no field and no index
/// signature.
fn is_empty_object(ty: &Type) -> bool {
    matches!(ty, Type::Object { fields, index: None, more_indexes } if fields.is_empty() && more_indexes.is_empty())
}

/// Whether `target` views a value of `whole`, an intersection of no
/// primitive, as one of its parts: the refinement of `whole` by a part.
fn views_part(whole: &Type, target: &Type) -> bool {
    let Type::Refined { original, ty } = target else {
        return false;
    };
    let mut intersection = &**original;
    while let Type::Alias { ty: inner, .. } | Type::Readonly(inner) = intersection {
        intersection = inner;
    }
    **original == *whole
        && matches!(whole.peel(), Type::Intersection(_))
        && matches!(intersection, Type::Intersection(parts)
            if parts.contains(&**ty) || holds_up_to_aliases(parts, ty))
}

/// Whether `ty` is one of `parts`, an alias inside it written out where the
/// part has its reference, or the reverse (`type X = [] & { [k: string]: X }`,
/// whose index signature's `X` is its back-edge inside `X` itself).
fn holds_up_to_aliases(parts: &[Type], ty: &Type) -> bool {
    let ty = as_alias_references(ty);
    parts.iter().any(|part| as_alias_references(part) == ty)
}

/// Whether `target` views a value of `whole`, an intersection of several
/// function types, as one of them at a call's arguments (`overload_sets`):
/// the refinement of `whole` by a function type of no rest parameter whose
/// parameters are the part's first ones, then elements of its rest
/// parameter, and which is the part's otherwise.
fn views_function_at_arguments(whole: &Type, target: &Type) -> bool {
    let Type::Refined { original, ty } = target else {
        return false;
    };
    **original == *whole
        && matches!(unlabeled(whole.peel()), Type::Intersection(parts)
            if parts.iter().filter(|part| matches!(part.peel(), Type::Function { .. })).count() > 1
                && parts.iter().any(|part| is_at_arguments(part, ty)))
}

/// Whether `target` is the function type `function` at a call's arguments: of
/// no rest parameter, its parameters the function's first ones, then elements
/// of its rest parameter, and the function's otherwise.
fn is_at_arguments(function: &Type, target: &Type) -> bool {
    let (
        Type::Function {
            generics: own_generics,
            params: own_params,
            optional: own_optional,
            ret: own_ret,
            has_rest,
            predicate: own_predicate,
        },
        Type::Function {
            generics,
            params,
            optional,
            ret,
            has_rest: false,
            predicate,
        },
    ) = (function.peel(), target)
    else {
        return false;
    };
    let (fixed, rest) = match own_params.split_last() {
        Some((rest, fixed)) if *has_rest => (fixed, Some(rest)),
        _ => (own_params.as_slice(), None),
    };
    let element = match rest.map(Type::peel) {
        Some(Type::Array(element)) => Some(&**element),
        _ => None,
    };
    generics == own_generics
        && ret == own_ret
        && predicate == own_predicate
        && *optional == own_optional.saturating_sub(fixed.len().saturating_sub(params.len()))
        && params
            .iter()
            .enumerate()
            .all(|(position, param)| fixed.get(position).or(element) == Some(param))
}

/// Whether `target` views a value of the function type `function` at the
/// arguments of a call that leaves some of its fixed parameters out
/// (`passed_arguments`' `at_passed_arguments`).
fn leaves_arguments_out(function: &Type, target: &Type) -> bool {
    let (
        Type::Function {
            params: own_params,
            has_rest,
            ..
        },
        Type::Function { params, .. },
    ) = (function.peel(), target)
    else {
        return false;
    };
    params.len() < own_params.len().saturating_sub(usize::from(*has_rest))
        && is_at_arguments(function, target)
}

/// Whether a value of `ty`, or of a member of its union, is of an
/// intersection of several function types.
fn has_overloads(ty: &Type) -> bool {
    let overloads = |ty: &Type| {
        matches!(unlabeled(ty.peel()), Type::Intersection(parts)
            if parts.iter().filter(|part| matches!(part.peel(), Type::Function { .. })).count() > 1)
    };
    match ty.peel() {
        Type::Union(members) => members.iter().any(overloads),
        _ => overloads(ty),
    }
}

/// Whether `op` is an arithmetic, a bitwise or a relational operator,
/// whose operands are numbers, bigints (or strings, for `+` and the
/// relations).
fn is_numeric_operator(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Add
            | BinOp::Sub
            | BinOp::Mul
            | BinOp::Div
            | BinOp::Rem
            | BinOp::Pow
            | BinOp::BitAnd
            | BinOp::BitOr
            | BinOp::BitXor
            | BinOp::Shl
            | BinOp::Shr
            | BinOp::UnsignedShr
            | BinOp::Lt
            | BinOp::Gt
            | BinOp::Le
            | BinOp::Ge
    )
}

/// Whether a value of `ty` is a union each member of which is a function
/// type, a generic value ([`is_generic_value`]; aliases' labels and a
/// type parameter's refinement by its bound aside) or an intersection of
/// one function type and other parts (INT-053): a callee viewed as the
/// function type of its call's union signature (`callees`'
/// `view_as_signature`; a dispatch group's field of `F | G`, INT-050).
/// (The lowering's own test, `callees`, is kept apart: the validator
/// checks the tree on its own.)
fn is_union_of_callables(ty: &Type) -> bool {
    let has_function_part = |member: &Type| {
        matches!(member.peel(), Type::Intersection(parts)
            if parts.iter().filter(|part| matches!(part.peel(), Type::Function { .. })).count() == 1)
    };
    matches!(ty.peel(), Type::Union(members)
    if members.iter().all(|member| {
        matches!(member.peel(), Type::Function { .. })
            || is_generic_value(member)
            || has_function_part(member)
    }))
}

/// Whether a value of `ty` is a union of interfaces (with a call
/// signature, which the checker resolved the call through) and function
/// types, one interface at least: a callee called through its union
/// signature's function type where the call passes a receiver
/// (`callees`' `lower_call_by_type`, I-350).
pub(super) fn is_union_with_interface_member(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Union(members)
    if members.iter().any(|member| matches!(member.peel(), Type::InterfaceRef { .. }))
        && members.iter().all(|member| {
            matches!(member.peel(), Type::InterfaceRef { .. } | Type::Function { .. })
        }))
}

/// Whether `ty` is an intersection with an interface's part (`S & ((a:
/// number) => string)` of an `S` with a call signature): a callee called
/// through the interface's signature (`callees`' `lower_signature_view_call`,
/// I-2042). (Of a primitive's too, `S & number`, which `peel` gives as the
/// primitive.)
fn is_intersection_with_interface_part(ty: &Type) -> bool {
    matches!(unlabeled(ty), Type::Intersection(parts)
        if parts.iter().any(|part| matches!(part.peel(), Type::InterfaceRef { .. })))
}

/// Whether `target` is the object type `ty` with one optional field more
/// that holds `undefined`, both with no index signature.
pub(super) fn adds_one_optional_field(ty: &Type, target: &Type) -> bool {
    let (
        Type::Object {
            fields,
            index: None,
            more_indexes,
        },
        Type::Object {
            fields: viewed,
            index: None,
            more_indexes: more_viewed,
        },
    ) = (ty.peel(), target)
    else {
        return false;
    };
    more_indexes.is_empty()
        && more_viewed.is_empty()
        && viewed.len() == fields.len().saturating_add(1)
        && fields
            .iter()
            .all(|(name, field)| viewed.get(name) == Some(field))
        && viewed
            .iter()
            .filter(|(name, _)| !fields.contains_key(*name))
            .all(|(_, field)| field.optional && field.ty.holds_undefined())
}

/// How the tree reads an element of type `element` of a value of type
/// `receiver`: as `elements::indexing` reads the value, and a class's
/// instance by the key's name where the element is generic (`C[K]`). The
/// validator's criterion of an `IndexAccess`, and the lowering's of a
/// type parameter's element (`keyed`'s `lower_generic_receiver`,
/// `pattern_reads`' computed key), which refuses a receiver it reads in
/// no way.
pub(super) fn element_indexing(
    receiver: &Type,
    element: &Type,
) -> Option<super::elements::Indexing> {
    match receiver.peel() {
        Type::ClassRef { .. } if is_generic_element(element) => {
            Some(super::elements::Indexing::ByName)
        }
        receiver => super::elements::indexing(receiver),
    }
}

/// Whether `ty`, the type of an element of a class's instance, is the
/// generic type of an element by a key of a type parameter (`C[K]`, the
/// erased slot), or that with `undefined` (a step of an optional chain).
fn is_generic_element(ty: &Type) -> bool {
    match ty.peel() {
        Type::Union(members) => {
            members.iter().any(|member| member.lowers_to_erased_slot())
                && members
                    .iter()
                    .all(|member| member.lowers_to_erased_slot() || *member == Type::Undefined)
        }
        other => other.lowers_to_erased_slot(),
    }
}

/// Whether a value of `ty` is a type parameter's or a generic
/// intersection's (`T & { extra?: number }`, which the tree holds as the
/// type parameter's refinement by the object type, or an intersection
/// with a type parameter part), or a generic indexed access's (`I[K]`,
/// I-363, or an intersection with one, `I[K] & {}` narrowed), without its
/// aliases' labels: its members are read through a view by its bound, a
/// type the validator does not know.
pub(super) fn is_generic_value(ty: &Type) -> bool {
    match unlabeled(ty) {
        Type::TypeVar(_) | Type::IndexedAccess { .. } => true,
        // The prelude's `NonNullable<T>` (`T & {}`) of a generic value: the
        // type of `t!` of a `T` (I-213).
        Type::AliasRef { mangled, args, .. } if *mangled == mangle::prelude("NonNullable") => {
            matches!(args.as_slice(), [arg] if is_generic_value(arg))
        }
        // A labelled utility type over one (`Omit<T, "v">`, I-429), whose
        // members are read through the utility at its bound: the tree
        // writes a labelled utility as the reference to its alias only
        // where the checker left it generic (`named`' `lower_aliased_type`),
        // whatever its arguments are lowered as (the object part of a
        // generic intersection, `Omit<Readonly<T> & { t: number }, "t">`,
        // I-480).
        Type::AliasRef { mangled, .. } if is_labelled_utility(mangled) => true,
        // A generic mapped type (an alias's of the script, `M<T>`, I-497),
        // which the tree writes only where the checker left it generic, and
        // whose members are read through its instance at the bound.
        Type::Mapped { .. } => true,
        Type::Refined { original, .. } => matches!(
            unlabeled(original),
            Type::TypeVar(_) | Type::IndexedAccess { .. }
        ),
        // (With a generic mapped type too: `M<T> & any[]`, what
        // `Array.isArray` narrows one to, INT-101.)
        Type::Intersection(parts) => parts.iter().any(|part| {
            matches!(
                unlabeled(part),
                Type::TypeVar(_) | Type::IndexedAccess { .. } | Type::Mapped { .. }
            ) || matches!(unlabeled(part), Type::AliasRef { mangled, .. }
                if is_labelled_utility(mangled))
        }),
        _ => false,
    }
}

/// Whether `mangled` names one of the prelude's utility types that map an
/// object's properties one by one (`Partial`, `Required`, `Readonly`,
/// `Pick`, `Omit`).
pub(super) fn is_labelled_utility(mangled: &MangledName) -> bool {
    super::named::Labelled::ALL
        .iter()
        .any(|labelled| *mangled == mangle::prelude(labelled.name()))
}

/// Whether `ty` is the type TypeScript gives a `for…in`'s key of a generic
/// object, `Extract<keyof T, string>` (`loops`' `key_type`).
fn is_loop_key(ty: &Type) -> bool {
    matches!(ty, Type::AliasRef { mangled, args, .. }
        if *mangled == mangle::prelude("Extract") && matches!(args.as_slice(), [_, Type::String]))
}

/// Whether a value of `ty` is of a union one member of which is a generic
/// value ([`is_generic_value`]): an operand viewed through its base
/// constraint (`number | T`, I-216).
fn holds_generic_value(ty: &Type) -> bool {
    matches!(unlabeled(ty), Type::Union(members) if members.iter().any(is_generic_value))
}

/// Whether every value of `ty` is `null` or `undefined`, or none is one:
/// `never`, or an intersection with one of these (`undefined & F`).
fn holds_no_present_value(ty: &Type) -> bool {
    let is_absent = |ty: &Type| matches!(ty.peel(), Type::Never | Type::Null | Type::Undefined);
    match ty.peel() {
        Type::Intersection(parts) => parts.iter().any(is_absent),
        ty => is_absent(ty),
    }
}

/// Whether `ty` is a function type and any function's
/// (`instantiated_parts`' `any_function`).
fn is_beside_any_function(ty: &Type) -> bool {
    matches!(ty, Type::Intersection(parts)
        if matches!(parts.as_slice(), [_, any] if *any == super::instantiated_parts::any_function()))
}

/// Whether `target` views a value of `whole`, a union with an
/// intersection member, as the parts of its intersections that read
/// elements (`keyed::indexed_view`, INT-033): the refinement of `whole` by
/// the union of its members with some intersections each viewed as one of
/// its parts, every member of the view one of the whole's or a part of
/// one of its intersections, and every member of the whole in the view or
/// an intersection with a part in it (aliases' labels aside, as a union
/// keeps one of two members that differ only by them). Linear in the
/// members and parts, each looked up in a set.
fn views_parts(whole: &Type, target: &Type) -> bool {
    let Type::Refined { original, ty } = target else {
        return false;
    };
    let Type::Union(members) = unlabeled(whole) else {
        return false;
    };
    // A defence: both callers hold the original to the viewed value's type.
    if **original != *whole {
        return false;
    }
    // (A union of objects one of which is an intersection with a generic
    // mapped type, viewed as any object, I-613.)
    if super::keyed::reads_objects_by_name(whole) {
        return **ty == Type::any_object();
    }
    let viewed: Vec<&Type> = match unlabeled(ty) {
        Type::Union(viewed) => viewed.iter().map(bare).collect(),
        other => vec![bare(other)],
    };
    let viewed_set: BTreeSet<&Type> = viewed.iter().copied().collect();
    let mut sources: BTreeSet<&Type> = BTreeSet::new();
    let mut intersections = 0usize;
    for member in members {
        let parts = intersection_parts(member);
        if !parts.is_empty() {
            intersections = intersections.saturating_add(1);
        }
        let in_view =
            viewed_set.contains(bare(member)) || parts.iter().any(|part| viewed_set.contains(part));
        if !in_view {
            return false;
        }
        sources.insert(bare(member));
        sources.extend(parts);
    }
    intersections > 0 && viewed.iter().all(|member| sources.contains(member))
}

/// Whether the view `ty` of a value of the union `whole`, which holds a
/// generic value viewed through its bound (which the validator does not
/// know), holds each other member of the union, or a part of it, or is the
/// view a test of an object's kind proves.
fn views_known_members(whole: &Type, ty: &Type) -> bool {
    let Type::Union(members) = unlabeled(whole) else {
        return false;
    };
    let viewed: BTreeSet<&Type> = match unlabeled(ty) {
        Type::Union(viewed) => viewed.iter().map(bare).collect(),
        other => BTreeSet::from([bare(other)]),
    };
    is_kind_view(ty)
        || members
            .iter()
            .filter(|member| !is_generic_value(member))
            .all(|member| {
                viewed.contains(bare(member))
                    || intersection_parts(member)
                        .iter()
                        .any(|part| viewed.contains(part))
            })
}

/// The parts of `member`, without their aliases' labels, where it is an
/// intersection of no primitive; none otherwise.
fn intersection_parts(member: &Type) -> Vec<&Type> {
    match unlabeled(member) {
        Type::Intersection(parts) if matches!(member.peel(), Type::Intersection(_)) => {
            parts.iter().map(bare).collect()
        }
        _ => Vec::new(),
    }
}

/// `ty` without the labels of the aliases above it.
fn bare(ty: &Type) -> &Type {
    let mut ty = ty;
    while let Type::Alias { ty: inner, .. } = ty {
        ty = inner;
    }
    ty
}

/// What a dispatch's chain reads (`dispatched_read`).
enum Dispatched {
    /// A member, by its name.
    Member(String),
    /// An element, by the key the dispatch holds (`keyed`): the last
    /// branch's index.
    Element(ExprId),
    /// Anything else, which reads no path.
    Other,
}

/// Whether `part` views `whole`, the type of an optional chain's held
/// value, as TypeScript's `getNonNullableType` makes it (`chains`): that
/// function drops `null`, `undefined` and `void` and keeps each other
/// member `X`, or makes it `X & {}` where the checker's facts say `X` may
/// be nullish (`getGlobalNonNullableTypeInstantiation`), which the tree
/// writes as `X`'s refinement (a type parameter's view through its
/// bound), the prelude's `NonNullable<X>`, an intersection of `X` and
/// `{}`, or, of `unknown`, `{}` itself. So each member of `part` stands
/// for a member of `whole` that is no nullish one, itself or its
/// non-nullable form; an alias inside a member is the same type whether
/// written out (`Alias`, as the view, the checker's fresh union, is
/// lowered) or as its back-edge (`AliasRef`, inside the held value's
/// recursive alias): both are compared as references. (A member the view
/// leaves out is one TypeScript found never present, `T & {}` of a `T`
/// that is only nullish.)
fn is_present_view(whole: &Type, part: &Type) -> bool {
    let mut present: BTreeSet<Type> = match whole.peel() {
        Type::Union(members) => members
            .iter()
            .map(|member| as_alias_references(member.peel()))
            .collect(),
        other => BTreeSet::from([as_alias_references(other)]),
    };
    present.retain(|member| !matches!(member, Type::Undefined | Type::Null | Type::Void));
    let held = |ty: &Type| present.contains(&as_alias_references(ty.peel()));
    let is_empty_object = |ty: &Type| {
        matches!(unlabeled(ty), Type::Object { fields, index: None, more_indexes }
            if fields.is_empty() && more_indexes.is_empty())
    };
    // (The view's members are not peeled: a type parameter's refinement
    // stands for the type parameter.)
    let viewed: Vec<&Type> = match unlabeled(part) {
        Type::Union(members) => members.iter().map(unlabeled).collect(),
        other => vec![other],
    };
    let stands_for = |member: &Type| -> bool {
        if held(member) {
            return true;
        }
        match unlabeled(member) {
            Type::Refined { original, .. } => held(original),
            Type::AliasRef { mangled, args, .. } if *mangled == mangle::prelude("NonNullable") => {
                // (The read of a generic access is held at the type of the
                // member it names, `unknown`, and viewed at its own.)
                matches!(args.as_slice(), [arg]
                    if held(arg) || (is_generic_value(arg) && present.contains(&Type::Unknown)))
            }
            Type::Intersection(parts) => {
                parts.iter().any(|part| held(part))
                    && parts.iter().all(|part| held(part) || is_empty_object(part))
            }
            other => is_empty_object(other) && present.contains(&Type::Unknown),
        }
    };
    !viewed.is_empty() && viewed.into_iter().all(stands_for)
}

/// `ty` with each alias in it, written out or not, as its reference
/// (`AliasRef`): the identity of the alias and its arguments. The
/// recursion is as deep as the type, which has passed the type limits.
fn as_alias_references(ty: &Type) -> Type {
    match ty {
        Type::Alias {
            mangled,
            package,
            name,
            args,
            ..
        } => Type::AliasRef {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: args.iter().map(as_alias_references).collect(),
        },
        other => submilli_front_end::type_size::map_children_infallible(other, as_alias_references),
    }
}

/// The type parameter whose value `ty` refines by a type of no class
/// (`T & {}`, `T & { e?: number }`), if it is such a refinement.
fn refined_parameter(ty: &Type) -> Option<&Type> {
    let Type::Refined { original, .. } = unlabeled(ty) else {
        return None;
    };
    let mut value = &**original;
    while let Type::Refined { original, .. } = unlabeled(value) {
        value = original;
    }
    (matches!(unlabeled(value), Type::TypeVar(_)) && class_parts(ty).is_empty()).then_some(value)
}

/// The classes whose instance `ty` is, each with its type arguments: of a
/// class's instance (`ClassRef`), of one refined (`this & { … }`, the
/// refinement's original; `A & T`, its refinement), and of each class's part of an intersection
/// (`A & { y: number }`, a brand, `A & B`: a value of it is a value of each
/// part), past aliases' labels. Empty for a type that is no class's
/// instance. A work list over the type's parts.
fn class_parts(ty: &Type) -> Vec<(&MangledName, &[Type])> {
    let mut found = Vec::new();
    let mut pending = vec![ty];
    while let Some(next) = pending.pop() {
        match next {
            Type::Alias { ty: inner, .. } | Type::Readonly(inner) => pending.push(inner),
            // (A refined value is a value of both: `this & { … }`, the
            // original's; `A & T`, `T` refined by `A`.)
            Type::Refined { original, ty } => pending.extend([&**ty, &**original]),
            Type::Intersection(parts) => pending.extend(parts.iter().rev()),
            Type::ClassRef { mangled, args, .. } => found.push((mangled, args.as_slice())),
            _ => {}
        }
    }
    found
}

/// Whether each member of `part` is a member of `whole`, aliases' labels
/// aside: compared as the tree writes them, a refinement as itself.
fn is_part_of(whole: &Type, part: &Type) -> bool {
    fn members(ty: &Type) -> Vec<&Type> {
        match unlabeled(ty) {
            Type::Union(members) => members.iter().map(unlabeled).collect(),
            other => vec![other],
        }
    }
    let whole: BTreeSet<&Type> = members(whole).into_iter().collect();
    members(part).iter().all(|member| whole.contains(member))
}

/// Whether `united`, a union of types of which `part` is one, holds each
/// member of `part`: as its own, or in the primitive that a union has in
/// their place (`"a" | string` is `string`, `E.A | E` and `E | number` are
/// the enum and `number`), and `never`, which it leaves out.
fn unites(united: &Type, part: &Type) -> bool {
    let members = match part.peel() {
        Type::Union(members) => members.as_slice(),
        _ => std::slice::from_ref(part),
    };
    let is_in_its_primitive = |member: &Type| {
        let mut whole = member.peel().clone();
        let primitive = match &mut whole {
            Type::Never => return true,
            Type::StringLiteral(_) | Type::TemplateLiteral { .. } => Type::String,
            Type::NumberLiteral(_) => Type::Number,
            Type::BigIntLiteral(_) => Type::BigInt,
            Type::BooleanLiteral(_) => Type::Boolean,
            Type::NumberEnum { member, .. } => {
                *member = None;
                Type::Number
            }
            Type::StringEnum { member, .. } => {
                *member = None;
                Type::String
            }
            _ => return false,
        };
        holds(united, &primitive) || holds(united, &whole)
    };
    holds(united, part)
        || members
            .iter()
            .all(|member| holds(united, member) || is_in_its_primitive(member))
}

/// Whether `part`, the view of a dispatch's held receiver of the type
/// `whole`, is a type the receiver holds: each member of `part` (a union's
/// members, or the type itself, without aliases' labels) a member of
/// `whole`, or a primitive where `whole` holds a value that is none (an
/// object type, an interface or a type parameter a primitive satisfies,
/// D-234); or the refinement of such a type (a type parameter's value
/// viewed through its bound or as a group's types).
fn holds(whole: &Type, part: &Type) -> bool {
    let members = |ty: &Type| -> Vec<Type> {
        match ty.peel() {
            Type::Union(members) => members.iter().map(|member| member.peel().clone()).collect(),
            other => vec![other.clone()],
        }
    };
    let is_primitive = |ty: &Type| {
        matches!(
            ty.peel(),
            Type::String
                | Type::StringLiteral(_)
                | Type::TemplateLiteral { .. }
                | Type::Number
                | Type::NumberLiteral(_)
                | Type::Boolean
                | Type::BooleanLiteral(_)
                | Type::BigInt
                | Type::BigIntLiteral(_)
        )
    };
    // A set of the whole's members, each looked up once: the check is
    // linear in the union's width.
    let mut whole_members: BTreeSet<Type> = members(whole).into_iter().collect();
    // (Every member of an enum is the enum, which its group is viewed as.)
    whole_members.extend(members(&Type::union(
        whole_members.iter().cloned().collect(),
    )));
    let holds_others = whole_members.iter().any(|member| !is_primitive(member));
    let contained = |part: &Type| {
        let parts = members(part);
        parts
            .iter()
            .all(|member| whole_members.contains(member) || (holds_others && is_primitive(member)))
            || {
                // (A member whose type names a recursive alias, `type N = string
                // | { length: N }`: written out in one, its reference in the
                // other.)
                let references: BTreeSet<Type> =
                    whole_members.iter().map(as_alias_references).collect();
                parts.iter().all(|member| {
                    references.contains(&as_alias_references(member))
                        || (holds_others && is_primitive(member))
                })
            }
    };
    if let Type::Refined { original, ty } = part {
        // (A part's view of a generic value's view by its bound, an
        // intersection: the tuple of the `[number, string] & { toString():
        // string }` of a `Required<T & { toString(): string }>`, INT-101.)
        if let Type::Refined { ty: view, .. } = original.as_ref()
            && matches!(unlabeled(view), Type::Intersection(parts) if parts.contains(&**ty))
            && holds(whole, original)
        {
            return true;
        }
        if **original != *whole && !contained(original) {
            return false;
        }
        // A part of a held intersection's (INT-031), or the parts of a
        // group's intersections that read elements (INT-033).
        if views_part(original, part) || views_parts(original, part) {
            return true;
        }
        // A refinement of a type parameter's values, or of a generic
        // intersection's (INT-033) or a deferred conditional type's
        // (I-598), is to its bound's view or a part of
        // it, which the validator does not know; another's is to types the
        // receiver holds, as a plain view's.
        // (A union's generic intersection, `T & { e?: number }`, is one by
        // its unpeeled form: its refinement peels to the object part.)
        let refines_parameter = is_generic_value(original)
            || holds_conditional_value(original)
            || members(original).iter().any(is_generic_value)
            || (holds_generic_value(original) && views_known_members(original, ty));
        return refines_parameter
            || members(ty).iter().all(|member| {
                whole_members.contains(member) || (holds_others && is_primitive(member))
            });
    }
    contained(part)
}

/// The type parameter an instantiated value of the tree type `ty` is
/// viewed through the bound of (`generic_values`' instantiation
/// expression, I-414): of a `T` itself (`false`), or of the prelude's
/// `NonNullable<T>` of it or its intersection with `{}`, `T & {}` (`true`,
/// its bound's `null`, `undefined` and `void` left out, I-470); `None` for
/// any other type, which the lowering does not view so. One criterion, the
/// lowering's and the validator's.
pub(super) fn instantiated_parameter(ty: &Type) -> Option<(&String, bool)> {
    match unlabeled(ty) {
        Type::TypeVar(name) => Some((name, false)),
        Type::Refined { original, ty } if is_empty_object(ty) => match original.as_ref() {
            Type::TypeVar(name) => Some((name, true)),
            _ => None,
        },
        Type::AliasRef { mangled, args, .. } if *mangled == mangle::prelude("NonNullable") => {
            // (Made non-nullable twice, `NonNullable<NonNullable<F>>`, it is
            // of the same bound.)
            match args.as_slice() {
                [arg] => instantiated_parameter(arg).map(|(name, _)| (name, true)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a value of `ty` is a conditional type's: one written, the
/// prelude's `Extract`, `Exclude` or `ReturnType`, which the tree writes as the reference
/// to its alias where the checker left it generic, or one of these made
/// non-nullable. One criterion, the lowering's and the validator's.
pub(super) fn is_conditional_value(ty: &Type) -> bool {
    let is_conditional = |ty: &Type| match unlabeled(ty) {
        Type::Conditional { .. } => true,
        Type::AliasRef { mangled, .. } => ["Extract", "Exclude", "ReturnType"]
            .iter()
            .any(|name| *mangled == mangle::prelude(name)),
        _ => false,
    };
    match unlabeled(ty) {
        Type::AliasRef { mangled, args, .. } if *mangled == mangle::prelude("NonNullable") => {
            matches!(args.as_slice(), [arg] if is_conditional(arg))
        }
        Type::Refined { original, ty } => is_empty_object(ty) && is_conditional(original),
        Type::Intersection(parts) => parts.iter().any(is_conditional),
        ty => is_conditional(ty),
    }
}

/// Whether a member of the tree type `ty` is a deferred conditional type's
/// ([`is_conditional_value`]), whose values a view reads through its bound.
fn holds_conditional_value(ty: &Type) -> bool {
    match unlabeled(ty) {
        Type::Union(members) => members.iter().any(is_conditional_value),
        ty => is_conditional_value(ty),
    }
}

/// Whether an instantiated value of the tree type `ty` is a generic indexed
/// access, or the prelude's `NonNullable` of one, or its intersection with
/// `{}` (`o[k]` of an `o: { a: F | null }`, `K extends "a"`; `{ a: F }[K] &
/// {}`, I-470), which `generic_values`' instantiation expression views
/// through its base constraint, a generic function type, as a receiver's
/// indexed access is viewed through its constraint (`calls`'
/// `is_bounded_indexed_access`). One criterion, the lowering's and the
/// validator's.
pub(super) fn instantiated_access(ty: &Type) -> bool {
    let is_access = |ty: &Type| matches!(unlabeled(ty), Type::IndexedAccess { .. });
    match unlabeled(ty) {
        Type::IndexedAccess { .. } => true,
        Type::AliasRef { mangled, args, .. } if *mangled == mangle::prelude("NonNullable") => {
            matches!(args.as_slice(), [arg] if instantiated_access(arg))
        }
        Type::Refined { original, ty } => is_empty_object(ty) && is_access(original),
        Type::Intersection(parts) => {
            matches!(parts.as_slice(), [first, second]
                if (is_access(first) && is_empty_object(second))
                    || (is_empty_object(first) && is_access(second)))
        }
        _ => false,
    }
}

/// The bounds of the type parameters `generics` declares that have one,
/// by name.
fn bounds_of(generics: &GenericParameters) -> BTreeMap<&str, &Type> {
    generics
        .constraints
        .iter()
        .map(|(name, bound)| (name.as_str(), bound))
        .collect()
}

/// Whether the key `key` is a read of a binding of no literal type: a
/// constant TypeScript names a property by from its declaration (`const
/// k: string = "a"`, `tryGetNameFromEntityNameExpression`), which the
/// tree does not say; a key of a literal type is compared by its literal.
/// A weakening the tree leaves no way around: the declaration's literal
/// is the checker's, not the tree's, so any such binding stands for a
/// property step (a parameter's read with one is a lowering defect this
/// rule does not catch; the lowering gives a parameter a `Key` step).
/// The binding's narrowed read is its read too (`if (key !== null)
/// leaves[key]` of a `const key: string | null = "k"`, which TypeScript
/// names `leaves.k` all the same, I-680): a `Narrowed` of the binding
/// itself (no chain). (A `LocalNarrowRef` is no key: it is only a
/// `Narrowed`'s own read, `Place::NarrowedRead`.)
fn is_named_constant(key: &submilli_front_end::typed_ast::TypedExpr) -> bool {
    let binding = match &key.kind {
        TypedExprKind::LocalRef { .. } | TypedExprKind::GlobalRef { .. } => true,
        // A binding's narrowed read, not `this`'s (a `this` key is no
        // named constant, INT-142's rust review, round 3).
        TypedExprKind::Narrowed { path, .. } => {
            path.chain.is_empty() && !matches!(path.root, BindingId::This)
        }
        _ => false,
    };
    binding
        && !matches!(
            key.ty.peel(),
            Type::StringLiteral(_) | Type::NumberLiteral(_)
        )
}

/// The `typeof` tag of the values of `ty`, a dispatch's view (its
/// refinement's type, a branded primitive's primitive).
fn typeof_tag_of(ty: &Type) -> TypeofTagKind {
    let tag = |ty: &Type| match ty.peel() {
        Type::String
        | Type::StringLiteral(_)
        | Type::TemplateLiteral { .. }
        | Type::StringEnum { .. } => TypeofTagKind::String,
        Type::Number | Type::NumberLiteral(_) | Type::NumberEnum { .. } => TypeofTagKind::Number,
        Type::Boolean | Type::BooleanLiteral(_) => TypeofTagKind::Boolean,
        Type::BigInt | Type::BigIntLiteral(_) => TypeofTagKind::BigInt,
        _ => TypeofTagKind::Object,
    };
    match ty.peel() {
        Type::Union(members) => match members.split_first() {
            Some((first, rest)) if rest.iter().all(|member| tag(member) == tag(first)) => {
                tag(first)
            }
            _ => TypeofTagKind::Object,
        },
        other => tag(other),
    }
}

/// The property name of the number `value`, as JavaScript writes it
/// (`1`, `1e+21`, `NaN`).
fn number_name(value: f64) -> String {
    submilli_tsc_core::jsnum::Number(value).to_string()
}

/// Whether `name` is a dispatch's temporary: its held receiver, callee
/// or argument (`#<role>_<n>`).
fn is_temporary(name: &str) -> bool {
    [
        super::dispatch::MEMBER_TEMPORARY,
        super::dispatch::CALLEE_TEMPORARY,
        super::dispatch::ARGUMENT_TEMPORARY,
        super::dispatch::KEY_TEMPORARY,
        super::assignments::ASSIGNED_TEMPORARY,
        super::assignments::UPDATED_TEMPORARY,
        super::held_updates::ADDED_TEMPORARY,
        super::assignments::INSTANCE_TEMPORARY,
        super::instantiated_parts::GENERIC_TEMPORARY,
        super::conditions::TYPEOF_TEMPORARY,
        super::member_writes::OBJECT_TEMPORARY,
        super::member_writes::PROPERTY_TEMPORARY,
        super::narrowing::NARROWED_TEMPORARY,
        super::chains::CHAIN_TEMPORARY,
        super::chains::ABSENT_TEMPORARY,
        super::chains::MISSING_TEMPORARY,
        super::chains::CALLED_TEMPORARY,
        super::ruled_out::ANY_TEMPORARY,
        super::member_casts::CAST_TEMPORARY,
        super::static_copies::REDECLARED_TEMPORARY,
        super::narrowed_this::OWN_TEMPORARY,
        super::private_names::BRAND_TEMPORARY,
        super::class_own_names::OWN_NAME_TEMPORARY,
    ]
    .iter()
    .any(|role| is_role(name, role))
}

/// Whether `name` is a temporary of the role `role` (`#<role>_<n>`).
fn is_role(name: &str, role: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(role))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// Whether `name` is a dispatched call's held argument (`#argument_<n>`).
fn is_held_argument(name: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(super::dispatch::ARGUMENT_TEMPORARY))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// Whether `name` is a dispatch's held receiver (`#member_<n>`).
fn is_held_receiver(name: &str) -> bool {
    name.strip_prefix('#')
        .and_then(|rest| rest.strip_prefix(super::dispatch::MEMBER_TEMPORARY))
        .is_some_and(|rest| rest.starts_with('_'))
}

/// Whether the tree's type `ty` is itself a primitive's or a literal's (no
/// alias, refinement or intersection of one), of which the lowering's test
/// of what a cast's check tests (`casts`' `untested_part`) finds nothing
/// untested: an unreached `this`'s checked use at it is checked
/// (`receivers`' `lower_unreached_checked`).
fn is_primitive_target(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Number
            | Type::NumberLiteral(_)
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::TemplateLiteral { .. }
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Null
            | Type::Undefined
            | Type::Void
    )
}

/// A kind of object a run-time test tells apart from the others
/// (`dispatch`'s `Test::Array`, `Test::Bytes`, INT-120).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ObjectKind {
    /// An array, by `Array.isArray`: arrays, tuples, regex match arrays.
    Array,
    /// A byte array, by `instanceof Uint8Array`.
    Bytes,
}

/// The kind of object whose values a view of the type `ty` holds alone,
/// if any: an array's (an array, a tuple, a regex match array, a union of
/// arrays and tuples) or a byte array's.
fn object_kind(ty: &Type) -> Option<ObjectKind> {
    if ty.is_regexp_match_array() || ty.is_array_like_union() {
        return Some(ObjectKind::Array);
    }
    match ty.peel() {
        Type::Array(_) | Type::Tuple(_) => Some(ObjectKind::Array),
        Type::Uint8Array => Some(ObjectKind::Bytes),
        _ => None,
    }
}

/// Whether `ty` is a view a test of an object's kind proves of a value of
/// a type that holds no such member (`dispatch`'s `built_in_view`, a value
/// of an object type an array or a byte array is, I-299): `unknown[]`,
/// `Uint8Array`.
fn is_kind_view(ty: &Type) -> bool {
    matches!(ty, Type::Uint8Array)
        || matches!(ty, Type::Array(element) if **element == Type::Unknown)
}

#[cfg(test)]
mod tests {
    use super::names_static_of;
    use std::collections::BTreeSet;

    #[test]
    fn a_static_is_named_by_a_class_of_the_tree_before_a_static_segment() {
        let types: BTreeSet<&str> = ["mod:@acme/p#a#C", "@acme/p#D", "mod:@acme/p#static#C"]
            .into_iter()
            .collect();
        // A class's static, at its first or a later static segment (of a
        // module named `static`).
        assert!(names_static_of("mod:@acme/p#a#C#static#m", &types));
        assert!(names_static_of("@acme/p#D#static#x#<own>#<get>", &types));
        assert!(names_static_of("mod:@acme/p#static#C#static#b", &types));
        // No class of the tree before it, or no static segment.
        assert!(!names_static_of("mod:@acme/p#a#Z#static#m", &types));
        assert!(!names_static_of("mod:@acme/p#a#g", &types));
        assert!(!names_static_of("mod:@acme/p#a#C", &types));
        assert!(!names_static_of("@acme/p#Dx#static#m", &types));
    }
}
