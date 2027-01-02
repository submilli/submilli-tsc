//! The round trip of the runtime's declarations (INT-002 acceptance): every
//! value, type and namespace of the prelude, the host packages and the
//! standard library is rendered, read by the pin's checker, found again
//! through the side table, and its checker types are lowered back to the
//! contract's `Type`, which must equal the declaration's. What the checker
//! cannot carry (parameter defaults, dispatch, `intrinsic`, doc comments,
//! spans, a class's `implements` and narrowing checks) stays in the side
//! table and is not compared.
//!
//! The lowering here reads checker types by their structure: flags,
//! literals, unions, type references (to arrays, tuples, and the rendered
//! interfaces and classes, named by the side table), aliases (an alias
//! being expanded is an `AliasRef` below itself, as upstream writes a
//! recursion back-edge), function and object types.

use std::collections::BTreeMap;

use submilli_front_end::types::LiteralF64;
use submilli_front_end::{
    ClassExtends, GenericParameters, IndexSignature, MangledName, MethodSig, ObjectField, Package,
    PackageDeclaration, Param, PropertySig, TupleType, Type, TypeKind, TypePredicate, ValueKind,
    Visibility,
};

use super::{Entry, GlobalScope, RuntimeDeclarations, Symbol, path_of};
use crate::ast::Ast;
use crate::boundary;
use crate::checker::Checker;
use crate::front_end::{Library, program_options};
use crate::prelude::{Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags, TypeId};
use crate::program::{self, CheckerPool, Program};
use crate::sources::literal_text;

/// A lowered member signature: generics, parameters (name, type, optional,
/// rest), return type and predicate.
type Lowered = (
    GenericParameters,
    Vec<(String, Type, bool, bool)>,
    Type,
    Option<TypePredicate>,
);

struct Lowerer<'s, 'd, 'c, 'a> {
    scope: &'s GlobalScope<'d>,
    ast: &'a Ast,
    checker: &'c mut Checker<'a>,
    /// The file index of each rendered file's syntax tree.
    files: BTreeMap<Node, usize>,
    /// Aliases being expanded.
    expanding: Vec<SymbolId>,
}

impl<'s, 'd, 'c, 'a> Lowerer<'s, 'd, 'c, 'a> {
    /// The entry a symbol's first rendered declaration stands for, and the
    /// file it is in.
    fn entry_of_symbol(&mut self, symbol: SymbolId) -> Option<(usize, Vec<String>, Entry<'d>)> {
        let symbol = self.checker.get_merged_symbol(symbol);
        let declarations = self.checker.sym(symbol).declarations.clone();
        for declaration in declarations {
            let file = crate::ast::get_source_file_of_node(self.ast, declaration);
            let Some(&index) = self.files.get(&file) else {
                continue;
            };
            let Some((path, meaning)) = path_of(self.ast, declaration) else {
                continue;
            };
            if let Some(entry) = self.scope.entries().at(index, &path, meaning) {
                return Some((index, path, *entry));
            }
        }
        None
    }

    /// The position of the function declaration `declaration` among its
    /// symbol's.
    fn function_declaration_position(&mut self, declaration: Node) -> usize {
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .filter(|declared| declared.kind(self.ast) == SyntaxKind::FunctionDeclaration)
            .position(|declared| *declared == declaration)
            .unwrap_or(usize::MAX)
    }

    fn named(&mut self, symbol: SymbolId) -> Option<(MangledName, Package, String, bool, bool)> {
        let (_, _, entry) = self.entry_of_symbol(symbol)?;
        let Symbol::Type(type_symbol) = entry.symbol else {
            return None;
        };
        let class = matches!(type_symbol.kind, TypeKind::Class { .. });
        let alias = matches!(type_symbol.kind, TypeKind::Alias { .. });
        Some((
            type_symbol.mangled_name.clone(),
            Package(entry.package.to_string()),
            type_symbol.name.clone(),
            class,
            alias,
        ))
    }

    fn lower(&mut self, t: TypeId) -> Type {
        if let Some(alias) = self.checker.ty(t).alias.clone() {
            let args: Vec<Type> = alias
                .type_arguments
                .iter()
                .map(|arg| self.lower(*arg))
                .collect();
            if let Some((mangled, package, name, _, true)) = self.named(alias.symbol) {
                if self.expanding.contains(&alias.symbol) {
                    return Type::AliasRef {
                        mangled,
                        package,
                        name,
                        args,
                    };
                }
                self.expanding.push(alias.symbol);
                let ty = self.lower_structure(t);
                self.expanding.pop();
                return Type::Alias {
                    mangled,
                    package,
                    name,
                    args,
                    ty: Box::new(ty),
                };
            }
        }
        self.lower_structure(t)
    }

    fn lower_structure(&mut self, t: TypeId) -> Type {
        let flags = self.checker.ty(t).flags;
        if flags.intersects(TypeFlags::ANY) {
            return Type::Error;
        }
        if flags.intersects(TypeFlags::UNKNOWN) {
            return Type::Unknown;
        }
        if flags.intersects(TypeFlags::STRING) {
            return Type::String;
        }
        if flags.intersects(TypeFlags::NUMBER) {
            return Type::Number;
        }
        if flags.intersects(TypeFlags::BIG_INT) {
            return Type::BigInt;
        }
        if flags.intersects(TypeFlags::BOOLEAN) {
            return Type::Boolean;
        }
        if flags.intersects(TypeFlags::VOID) {
            return Type::Void;
        }
        if flags.intersects(TypeFlags::UNDEFINED) {
            return Type::Undefined;
        }
        if flags.intersects(TypeFlags::NULL) {
            return Type::Null;
        }
        if flags.intersects(TypeFlags::NEVER) {
            return Type::Never;
        }
        if flags.intersects(TypeFlags::NON_PRIMITIVE) {
            return Type::NonPrimitive;
        }
        if flags.intersects(TypeFlags::ENUM | TypeFlags::ENUM_LITERAL) {
            return self.lower_enum(t);
        }
        if flags.intersects(TypeFlags::BOOLEAN_LITERAL) {
            return Type::BooleanLiteral(
                t == self.checker.true_type || t == self.checker.regular_true_type,
            );
        }
        if flags.intersects(
            TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL | TypeFlags::BIG_INT_LITERAL,
        ) {
            return match self.checker.ty(t).as_literal_type().value.clone() {
                Some(crate::checker::LiteralValue::String(text)) => {
                    Type::StringLiteral(literal_text(&text))
                }
                Some(crate::checker::LiteralValue::Number(number)) => {
                    Type::NumberLiteral(LiteralF64(number.0))
                }
                Some(crate::checker::LiteralValue::PseudoBigInt(value)) => {
                    Type::BigIntLiteral(value.to_string())
                }
                other => panic!("literal {other:?}"),
            };
        }
        if flags.intersects(TypeFlags::STRING_MAPPING) {
            // `Uppercase<S>` over a type parameter: the intrinsic alias's
            // mapping, named by its symbol.
            let (symbol, target) = {
                let ty = self.checker.ty(t);
                (ty.symbol, ty.as_string_mapping_type().target())
            };
            let (mangled, package, name, _, _) = self
                .named(symbol)
                .expect("a string mapping of the internal file's");
            return Type::AliasRef {
                mangled,
                package,
                name,
                args: vec![self.lower(target)],
            };
        }
        if flags.intersects(TypeFlags::SUBSTITUTION) {
            // `NoInfer<T>` (`getNoInferType`), the one substitution a
            // declaration writes: no symbol names it, so the internal
            // file's `NoInfer` entry does.
            let (base, constraint) = {
                let substitution = self.checker.ty(t).as_substitution_type();
                (substitution.base_type(), substitution.constraint)
            };
            assert_eq!(constraint, self.checker.unknown_type, "a NoInfer type");
            let path = ["NoInfer".to_string()];
            let entry = self
                .scope
                .entries()
                .at(super::INTERNAL_INDEX, &path, super::entries::Meaning::Type)
                .expect("the internal file's NoInfer");
            let Symbol::Type(symbol) = entry.symbol else {
                panic!("NoInfer is a type");
            };
            return Type::AliasRef {
                mangled: symbol.mangled_name.clone(),
                package: Package(entry.package.to_string()),
                name: symbol.name.clone(),
                args: vec![self.lower(base)],
            };
        }
        if flags.intersects(TypeFlags::INDEX) {
            let operand = self.checker.ty(t).as_index_type().target();
            return Type::KeyOf(Box::new(self.lower(operand)));
        }
        if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            let access = self.checker.ty(t).as_indexed_access_type();
            let (object, index) = (access.object_type(), access.index_type());
            return Type::indexed_access(self.lower(object), self.lower(index));
        }
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            let symbol = self.checker.ty(t).symbol;
            return Type::TypeVar(
                self.ast
                    .names
                    .text(&self.checker.sym(symbol).name)
                    .to_string(),
            );
        }
        if flags.intersects(TypeFlags::UNION) {
            let members = self
                .checker
                .ty(t)
                .as_union_type()
                .union_or_intersection
                .types()
                .to_vec();
            return Type::union(
                members
                    .into_iter()
                    .map(|member| self.lower(member))
                    .collect(),
            );
        }
        if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let template = self.checker.ty(t).as_template_literal_type().clone();
            return Type::TemplateLiteral {
                parts: template
                    .texts()
                    .iter()
                    .map(|text| literal_text(text))
                    .collect(),
                substitutions: template.types.iter().map(|ty| self.lower(*ty)).collect(),
            };
        }
        if flags.intersects(TypeFlags::OBJECT) {
            return self.lower_object(t);
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            // `{ fields } & { [key in string]: V }` (`render::object_type`).
            let members = self
                .checker
                .ty(t)
                .as_intersection_type()
                .union_or_intersection
                .types()
                .to_vec();
            let lowered: Vec<Type> = members
                .into_iter()
                .map(|member| self.lower(member))
                .collect();
            // (Of a type parameter, `T & U` of `Object.assign`.)
            if lowered
                .iter()
                .any(|member| matches!(member, Type::TypeVar(_)))
            {
                return Type::intersection(lowered);
            }
            let mut fields = BTreeMap::new();
            let mut signatures = Vec::new();
            for member in lowered {
                match member {
                    Type::Object {
                        fields: own,
                        index: own_index,
                        more_indexes: own_more,
                    } => {
                        fields.extend(own);
                        signatures.extend(own_index.into_iter().chain(own_more));
                    }
                    other => panic!("an intersection with {other:?}"),
                }
            }
            let (index, more_indexes) = submilli_front_end::split_index_signatures(signatures);
            return Type::Object {
                more_indexes,
                fields,
                index,
            };
        }
        panic!("a type of flags {flags:?}");
    }

    /// An enum (`E`) or one of its members (`E.A`).
    fn lower_enum(&mut self, t: TypeId) -> Type {
        let symbol = self.checker.ty(t).symbol;
        let member = self
            .checker
            .sym(symbol)
            .flags
            .intersects(crate::prelude::SymbolFlags::ENUM_MEMBER);
        let enum_symbol = if member {
            self.checker.sym(symbol).parent
        } else {
            symbol
        };
        let (_, _, entry) = self.entry_of_symbol(enum_symbol).expect("a rendered enum");
        let Symbol::Type(enum_type) = entry.symbol else {
            panic!("an enum entry");
        };
        let mangled = enum_type.mangled_name.clone();
        let package = Package(entry.package.to_string());
        let name = enum_type.name.clone();
        let member_name = || {
            self.ast
                .names
                .text(&self.checker.sym(symbol).name)
                .to_string()
        };
        match &enum_type.kind {
            TypeKind::NumberEnum { variants, .. } => Type::NumberEnum {
                member: member.then(|| {
                    let name = member_name();
                    let value = variants
                        .iter()
                        .find(|(variant, _)| *variant == name)
                        .map_or(f64::NAN, |(_, value)| *value);
                    submilli_front_end::types::EnumMember::new(
                        &name,
                        LiteralF64(value),
                        variants.len(),
                    )
                }),
                mangled,
                package,
                name,
            },
            TypeKind::StringEnum { variants, .. } => Type::StringEnum {
                member: member.then(|| {
                    let name = member_name();
                    let value = variants
                        .iter()
                        .find(|(variant, _)| *variant == name)
                        .map_or(String::new(), |(_, value)| value.clone());
                    submilli_front_end::types::EnumMember::new(&name, value, variants.len())
                }),
                mangled,
                package,
                name,
            },
            other => panic!("an enum's kind {other:?}"),
        }
    }

    fn lower_object(&mut self, t: TypeId) -> Type {
        let object_flags = self.checker.ty(t).object_flags;
        if object_flags.intersects(crate::prelude::ObjectFlags::REFERENCE) {
            let target = self.checker.ty(t).target();
            let args: Vec<TypeId> = self.checker.get_type_arguments(t).to_vec();
            if target == self.checker.global_array_type {
                return Type::Array(Box::new(self.lower(args[0])));
            }
            if target == self.checker.global_readonly_array_type {
                return Type::Readonly(Box::new(Type::Array(Box::new(self.lower(args[0])))));
            }
            if self
                .checker
                .ty(target)
                .object_flags
                .intersects(crate::prelude::ObjectFlags::TUPLE)
            {
                let tuple = self.checker.ty(target).as_tuple_type().clone();
                let elements: Vec<Type> = args
                    .iter()
                    .take(tuple.element_infos.len())
                    .map(|arg| self.lower(*arg))
                    .collect();
                let optional = tuple
                    .element_infos
                    .iter()
                    .filter(|info| {
                        info.flags
                            .intersects(crate::prelude::ElementFlags::OPTIONAL)
                    })
                    .count();
                let lowered = Type::Tuple(TupleType {
                    variadic: None,
                    elements,
                    optional,
                });
                return if tuple.readonly {
                    Type::Readonly(Box::new(lowered))
                } else {
                    lowered
                };
            }
            return self.lower_named(target, &args);
        }
        if object_flags.intersects(crate::prelude::ObjectFlags::CLASS_OR_INTERFACE) {
            return self.lower_named(t, &[]);
        }
        // An anonymous object or function type, or a mapped type.
        let calls = self
            .checker
            .get_signatures_of_type(t, SignatureKind::CALL)
            .to_vec();
        let properties = self.checker.get_properties_of_type(t).to_vec();
        let indexes = self.checker.get_index_infos_of_type(t).to_vec();
        if properties.is_empty() && indexes.is_empty() && calls.len() == 1 {
            let declaration = self.checker.sig(calls[0]).declaration;
            return self.function_type(declaration);
        }
        let mapped = object_flags.intersects(crate::prelude::ObjectFlags::MAPPED);
        let mut fields = BTreeMap::new();
        for property in properties {
            let (name, field) = self.object_field(property);
            fields.insert(name, field);
        }
        let signatures = indexes
            .iter()
            .map(|index| {
                let info = self.checker.index_info(*index).clone();
                let key = self.lower(info.key_type);
                IndexSignature {
                    string_keyof_includes_number: !mapped && key == Type::String,
                    key: Box::new(key),
                    value: Box::new(self.lower(info.value_type)),
                    readonly: info.is_readonly,
                }
            })
            .collect();
        let (index, more_indexes) = submilli_front_end::split_index_signatures(signatures);
        Type::Object {
            more_indexes,
            fields,
            index,
        }
    }

    /// A reference to a rendered interface or class, by the side table.
    fn lower_named(&mut self, target: TypeId, args: &[TypeId]) -> Type {
        let symbol = self.checker.ty(target).symbol;
        let name = self
            .ast
            .names
            .text(&self.checker.sym(symbol).name)
            .to_string();
        let mut lowered_args: Vec<Type> = args.iter().map(|arg| self.lower(*arg)).collect();
        // The views of read-only collections (`internal`).
        if let Some((collection, _, _)) = super::render::READONLY_VIEWS
            .iter()
            .find(|(_, view, _)| *view == name)
        {
            let declarations = self.checker.sym(symbol).declarations.clone();
            let internal = declarations.iter().all(|declaration| {
                self.files
                    .get(&crate::ast::get_source_file_of_node(self.ast, *declaration))
                    == Some(&1)
            });
            if internal {
                let generics = self.type_parameter_count(target);
                lowered_args.truncate(generics);
                let mangled = submilli_front_end::mangle::prelude(collection);
                let name = (*collection).to_string();
                // `Map` and `Set` are classes since SUB-489.
                let inner = if matches!(*collection, "Map" | "Set") {
                    Type::ClassRef {
                        mangled,
                        package: Package::prelude(),
                        name,
                        args: lowered_args,
                    }
                } else {
                    Type::InterfaceRef {
                        mangled,
                        package: Package::prelude(),
                        name,
                        args: lowered_args,
                    }
                };
                return if *collection == "Array" {
                    match inner {
                        Type::InterfaceRef { mut args, .. } => {
                            Type::Readonly(Box::new(Type::Array(Box::new(args.remove(0)))))
                        }
                        other => other,
                    }
                } else {
                    Type::Readonly(Box::new(inner))
                };
            }
        }
        let Some((mangled, package, name, class, _)) = self.named(symbol) else {
            panic!("a reference to `{name}`, which no entry declares");
        };
        if mangled == submilli_front_end::mangle::prelude("Uint8Array") {
            return Type::Uint8Array;
        }
        let generics = self.type_parameter_count(target);
        // `Iterable`'s two parameters for the pin (`render::ITERABLE`).
        let generics = if name == super::render::ITERABLE {
            1
        } else {
            generics
        };
        lowered_args.truncate(generics);
        if class {
            Type::ClassRef {
                mangled,
                package,
                name,
                args: lowered_args,
            }
        } else {
            Type::InterfaceRef {
                mangled,
                package,
                name,
                args: lowered_args,
            }
        }
    }

    fn type_parameter_count(&mut self, target: TypeId) -> usize {
        let symbol = self.checker.ty(target).symbol;
        let declarations = self.checker.sym(symbol).declarations.clone();
        declarations
            .first()
            .map_or(0, |declaration| declaration.type_parameters(self.ast).len())
    }

    /// A property of an object type: its name and field, from its
    /// declaration.
    fn object_field(&mut self, property: SymbolId) -> (String, ObjectField) {
        let name = self
            .ast
            .names
            .text(&self.checker.sym(property).name)
            .to_string();
        let declaration = self.checker.sym(property).declarations[0];
        let optional = declaration.question_token(self.ast).is_some();
        let readonly = has_readonly(self.ast, declaration);
        match declaration.kind(self.ast) {
            SyntaxKind::MethodSignature => (
                name,
                ObjectField {
                    ty: self.function_type(declaration),
                    optional,
                    readonly,
                    method: true,
                },
            ),
            _ => {
                let ty = self.type_of_node(declaration.type_(self.ast));
                (
                    name,
                    ObjectField {
                        ty,
                        optional,
                        readonly,
                        method: false,
                    },
                )
            }
        }
    }

    fn type_of_node(&mut self, node: Node) -> Type {
        let t = self.checker.get_type_from_type_node(node);
        self.lower(t)
    }

    /// The `Type::Function` of a signature declaration, with its own type
    /// parameters (a generic function type's, SUB-2137).
    fn function_type(&mut self, declaration: Node) -> Type {
        let (generics, params, ret, predicate) = self.signature(declaration);
        let has_rest = params.last().is_some_and(|(_, _, _, rest)| *rest);
        let optional = params
            .iter()
            .filter(|(_, _, optional, _)| *optional)
            .count();
        Type::Function {
            generics,
            params: params.into_iter().map(|(_, ty, _, _)| ty).collect(),
            optional,
            ret: Box::new(ret),
            predicate: predicate.map(Box::new),
            has_rest,
        }
    }

    /// A signature declaration's generics, parameters, return type and
    /// predicate, from its syntax resolved by the checker.
    fn signature(&mut self, declaration: Node) -> Lowered {
        let generics = self.type_parameters(declaration);
        let parameter_nodes: Vec<Node> = declaration.parameters(self.ast).iter().collect();
        let mut params = Vec::new();
        for parameter in &parameter_nodes {
            let name = text_of_name(self.ast, *parameter);
            let ty = self.type_of_node(parameter.type_(self.ast));
            let rest = parameter.dot_dot_dot_token(self.ast).is_some();
            let optional = parameter.question_token(self.ast).is_some();
            params.push((name, ty, optional, rest));
        }
        let return_node = declaration.type_(self.ast);
        // (A constructor has none.)
        let is_predicate =
            return_node.is_some() && return_node.kind(self.ast) == SyntaxKind::TypePredicate;
        let (ret, predicate) = if is_predicate {
            // (`this is S[]`, `Array#every`'s.)
            let named = return_node.parameter_name(self.ast);
            let (subject, index) = if named.kind(self.ast) == SyntaxKind::ThisType {
                (submilli_front_end::PredicateSubject::This, 0)
            } else {
                let name = text_of(self.ast, named);
                let index = parameter_nodes
                    .iter()
                    .position(|parameter| text_of_name(self.ast, *parameter) == name)
                    .expect("the predicate names a parameter");
                (submilli_front_end::PredicateSubject::Parameter, index)
            };
            let asserted = self.type_of_node(return_node.type_(self.ast));
            (
                Type::Boolean,
                Some(TypePredicate {
                    kind: submilli_front_end::PredicateKind::Guard,
                    parameter_index: u32::try_from(index).unwrap(),
                    asserted_type: asserted,
                    subject,
                }),
            )
        } else if return_node.is_some() {
            (self.type_of_node(return_node), None)
        } else {
            (Type::Void, None)
        };
        (generics, params, ret, predicate)
    }
}

impl Lowerer<'_, '_, '_, '_> {
    /// A declaration's type parameters, each with its `extends` constraint
    /// as the checker resolves it.
    fn type_parameters(&mut self, declaration: Node) -> GenericParameters {
        let mut generics = GenericParameters::default();
        let parameters: Vec<Node> = declaration.type_parameters(self.ast).iter().collect();
        for parameter in parameters {
            let name = text_of_name(self.ast, parameter);
            let constraint = parameter.constraint(self.ast);
            if constraint.is_some() {
                let bound = self.type_of_node(constraint);
                generics.constraints.insert(name.clone(), bound);
            }
            generics.names.push(name);
        }
        generics
    }
}

fn text_of(ast: &Ast, node: Node) -> String {
    crate::sources::text_of(node.text(ast))
}

/// [`round_trip_entry`] of the class `symbol` rendered as an interface
/// beside the value of its name (`render`'s `class_interface`): its type
/// parameters, its public fields as properties (no private name, no
/// internal slot), its accessors of no field, and its public methods.
fn round_trip_class_interface(
    lowerer: &mut Lowerer<'_, '_, '_, '_>,
    declaration: Node,
    symbol: &submilli_front_end::TypeSymbol,
    label: &str,
    problems: &mut Vec<String>,
) {
    let ast = lowerer.ast;
    let TypeKind::Class {
        generics,
        fields,
        methods,
        method_visibility,
        accessors,
        ..
    } = &symbol.kind
    else {
        return;
    };
    let lowered_generics = lowerer.type_parameters(declaration);
    compare(problems, label, "generics", &lowered_generics, generics);
    let mut lowered_properties = BTreeMap::new();
    let mut lowered_methods = BTreeMap::new();
    let mut lowered_accessors = Vec::new();
    for member in declaration.members(ast).iter() {
        let name = text_of_name(ast, member);
        match member.kind(ast) {
            SyntaxKind::PropertySignature => {
                let ty = lowerer.type_of_node(member.type_(ast));
                lowered_properties.insert(
                    name,
                    (
                        ty,
                        has_readonly(ast, member),
                        member.question_token(ast).is_some(),
                    ),
                );
            }
            SyntaxKind::MethodSignature => {
                lowered_methods.insert(name, lowerer.signature(member));
            }
            SyntaxKind::GetAccessor => {
                let ty = lowerer.type_of_node(member.type_(ast));
                lowered_accessors.push((format!("get {name}"), ty));
            }
            SyntaxKind::SetAccessor => {
                let parameter = member.parameters(ast).iter().next().expect("a value");
                let ty = lowerer.type_of_node(parameter.type_(ast));
                lowered_accessors.push((format!("set {name}"), ty));
            }
            other => problems.push(format!("{label}: unexpected member {other:?}")),
        }
    }
    let expected_properties: BTreeMap<String, (Type, bool, bool)> = fields
        .iter()
        .filter(|(_, sig)| sig.visibility == Visibility::Public && !sig.private_name)
        .map(|(name, sig)| (name.clone(), (sig.ty.clone(), sig.readonly, sig.optional)))
        .collect();
    compare(
        problems,
        label,
        "properties",
        &lowered_properties,
        &expected_properties,
    );
    let expected_methods: BTreeMap<String, Lowered> = methods
        .iter()
        .filter(|(name, sig)| {
            !sig.private_name
                && method_visibility.get(*name).copied().unwrap_or_default() == Visibility::Public
        })
        .map(|(name, sig)| (name.clone(), expected_method(sig)))
        .collect();
    compare(
        problems,
        label,
        "methods",
        &lowered_methods,
        &expected_methods,
    );
    let mut expected_accessors: Vec<(String, Type)> = accessors
        .iter()
        .filter(|accessor| !fields.contains_key(accessor.name()) && !accessor.private_name())
        .map(|accessor| match accessor {
            submilli_front_end::AccessorSig::Getter { name, ret_ty, .. } => {
                (format!("get {name}"), ret_ty.clone())
            }
            submilli_front_end::AccessorSig::Setter { name, param, .. } => {
                (format!("set {name}"), param.ty.clone())
            }
        })
        .collect();
    expected_accessors.sort_by(|a, b| a.0.cmp(&b.0));
    lowered_accessors.sort_by(|a, b| a.0.cmp(&b.0));
    compare(
        problems,
        label,
        "accessors",
        &lowered_accessors,
        &expected_accessors,
    );
}

fn text_of_name(ast: &Ast, node: Node) -> String {
    let name = node.name(ast);
    if name.kind(ast) == SyntaxKind::StringLiteral {
        literal_text(name.text(ast))
    } else {
        text_of(ast, name)
    }
}

fn has_readonly(ast: &Ast, node: Node) -> bool {
    has_modifier(ast, node, SyntaxKind::ReadonlyKeyword)
}

/// The visibility a class member's modifiers write (`private`,
/// `protected`, or neither).
fn modifier_visibility(ast: &Ast, node: Node) -> Visibility {
    if has_modifier(ast, node, SyntaxKind::PrivateKeyword) {
        Visibility::Private
    } else if has_modifier(ast, node, SyntaxKind::ProtectedKeyword) {
        Visibility::Protected
    } else {
        Visibility::Public
    }
}

fn has_modifier(ast: &Ast, node: Node, kind: SyntaxKind) -> bool {
    node.modifiers(ast)
        .nodes(ast)
        .iter()
        .any(|modifier| modifier.kind(ast) == kind)
}

/// `params` without what the checker cannot carry: a default is the side
/// table's, and a parameter with one renders optional (`is_omittable`).
fn expected_params(params: &[Param]) -> Vec<(String, Type, bool, bool)> {
    params
        .iter()
        .map(|param| {
            (
                param.name.clone(),
                param.ty.clone(),
                param.is_omittable() && !param.rest,
                param.rest,
            )
        })
        .collect()
}

fn expected_method(sig: &MethodSig) -> Lowered {
    (
        sig.generics.clone(),
        expected_params(&sig.params),
        sig.ret.clone(),
        sig.predicate.clone(),
    )
}

/// `ty` with what names one type in two ways made one: a union's members
/// flattened and sorted (a set; the runtime's hand-written declarations do
/// not always build them through `Type::union`: at `88625380` and `b13b1727` the
/// prelude's `Temporal.PlainDate#toZonedDateTime` takes `A | (string | B)`),
/// and an alias as its name and arguments (its body is compared at the
/// alias's own declaration).
fn normalized(ty: &Type) -> Type {
    let all = |types: &[Type]| types.iter().map(normalized).collect::<Vec<_>>();
    match ty {
        Type::Union(members) => {
            let mut members: Vec<Type> = all(members)
                .into_iter()
                .flat_map(|member| match member {
                    Type::Union(nested) => nested,
                    member => vec![member],
                })
                .collect();
            members.sort();
            members.dedup();
            Type::Union(members)
        }
        Type::Alias {
            mangled,
            package,
            name,
            args,
            ..
        }
        | Type::AliasRef {
            mangled,
            package,
            name,
            args,
        } => Type::AliasRef {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: all(args),
        },
        Type::InterfaceRef {
            mangled,
            package,
            name,
            args,
        } => Type::InterfaceRef {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: all(args),
        },
        Type::ClassRef {
            mangled,
            package,
            name,
            args,
        } => Type::ClassRef {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: all(args),
        },
        Type::Array(element) => Type::Array(Box::new(normalized(element))),
        Type::Readonly(inner) => Type::Readonly(Box::new(normalized(inner))),
        Type::KeyOf(operand) => Type::KeyOf(Box::new(normalized(operand))),
        Type::IndexedAccess { object, index } => {
            Type::indexed_access(normalized(object), normalized(index))
        }
        Type::Tuple(tuple) => Type::Tuple(TupleType {
            variadic: None,
            elements: all(&tuple.elements),
            optional: tuple.optional,
        }),
        Type::Function {
            generics,
            params,
            optional,
            ret,
            predicate,
            has_rest,
        } => Type::Function {
            generics: GenericParameters {
                names: generics.names.clone(),
                constraints: Box::new(
                    generics
                        .constraints
                        .iter()
                        .map(|(name, bound)| (name.clone(), normalized(bound)))
                        .collect(),
                ),
                defaults: Box::default(),
            },
            params: all(params),
            optional: *optional,
            ret: Box::new(normalized(ret)),
            predicate: predicate.as_ref().map(|predicate| {
                Box::new(TypePredicate {
                    kind: submilli_front_end::PredicateKind::Guard,
                    parameter_index: predicate.parameter_index,
                    asserted_type: normalized(&predicate.asserted_type),
                    subject: submilli_front_end::PredicateSubject::Parameter,
                })
            }),
            has_rest: *has_rest,
        },
        Type::Object {
            fields,
            index,
            more_indexes,
        } => Type::Object {
            more_indexes: more_indexes
                .iter()
                .map(|index| IndexSignature {
                    key: Box::new(normalized(&index.key)),
                    value: Box::new(normalized(&index.value)),
                    ..index.clone()
                })
                .collect(),
            fields: fields
                .iter()
                .map(|(name, field)| {
                    (
                        name.clone(),
                        ObjectField {
                            ty: normalized(&field.ty),
                            ..field.clone()
                        },
                    )
                })
                .collect(),
            index: index.as_ref().map(|index| IndexSignature {
                key: Box::new(normalized(&index.key)),
                value: Box::new(normalized(&index.value)),
                ..index.clone()
            }),
        },
        Type::TemplateLiteral {
            parts,
            substitutions,
        } => Type::TemplateLiteral {
            parts: parts.clone(),
            substitutions: all(substitutions),
        },
        other => other.clone(),
    }
}

/// `value`'s `Debug` with every type in it normalized ([`normalized`]).
trait Normalize {
    fn normalize(&self) -> Self;
}

impl Normalize for Type {
    fn normalize(&self) -> Self {
        normalized(self)
    }
}

impl<A: Normalize, B: Normalize> Normalize for (A, B) {
    fn normalize(&self) -> Self {
        (self.0.normalize(), self.1.normalize())
    }
}

impl<A: Normalize, B: Normalize, C: Normalize> Normalize for (A, B, C) {
    fn normalize(&self) -> Self {
        (self.0.normalize(), self.1.normalize(), self.2.normalize())
    }
}

impl<A: Normalize, B: Normalize, C: Normalize, D: Normalize> Normalize for (A, B, C, D) {
    fn normalize(&self) -> Self {
        (
            self.0.normalize(),
            self.1.normalize(),
            self.2.normalize(),
            self.3.normalize(),
        )
    }
}

impl<A: Normalize, B: Normalize, C: Normalize, D: Normalize, E: Normalize> Normalize
    for (A, B, C, D, E)
{
    fn normalize(&self) -> Self {
        (
            self.0.normalize(),
            self.1.normalize(),
            self.2.normalize(),
            self.3.normalize(),
            self.4.normalize(),
        )
    }
}

impl Normalize for bool {
    fn normalize(&self) -> Self {
        *self
    }
}

impl Normalize for Visibility {
    fn normalize(&self) -> Self {
        *self
    }
}

impl Normalize for String {
    fn normalize(&self) -> Self {
        self.clone()
    }
}

impl<T: Normalize> Normalize for Vec<T> {
    fn normalize(&self) -> Self {
        self.iter().map(Normalize::normalize).collect()
    }
}

impl<T: Normalize> Normalize for Option<T> {
    fn normalize(&self) -> Self {
        self.as_ref().map(Normalize::normalize)
    }
}

impl<T: Normalize> Normalize for BTreeMap<String, T> {
    fn normalize(&self) -> Self {
        self.iter()
            .map(|(name, value)| (name.clone(), value.normalize()))
            .collect()
    }
}

impl Normalize for GenericParameters {
    fn normalize(&self) -> Self {
        GenericParameters {
            names: self.names.clone(),
            constraints: Box::new(self.constraints.normalize()),
            defaults: Box::default(),
        }
    }
}

impl Normalize for TypePredicate {
    fn normalize(&self) -> Self {
        TypePredicate {
            kind: submilli_front_end::PredicateKind::Guard,
            parameter_index: self.parameter_index,
            asserted_type: normalized(&self.asserted_type),
            subject: submilli_front_end::PredicateSubject::Parameter,
        }
    }
}

impl Normalize for IndexSignature {
    fn normalize(&self) -> Self {
        IndexSignature {
            key: Box::new(normalized(&self.key)),
            value: Box::new(normalized(&self.value)),
            ..self.clone()
        }
    }
}

impl Normalize for ClassExtends {
    fn normalize(&self) -> Self {
        ClassExtends {
            parent: self.parent.clone(),
            args: self.args.iter().map(normalized).collect(),
        }
    }
}

/// The differences of one entry, as lines.
fn compare<T: PartialEq + std::fmt::Debug + Normalize>(
    problems: &mut Vec<String>,
    label: &str,
    what: &str,
    ours: &T,
    theirs: &T,
) {
    let (ours, theirs) = (ours.normalize(), theirs.normalize());
    if ours != theirs {
        problems.push(format!(
            "{label}: {what}:\n  checker:     {ours:?}\n  declaration: {theirs:?}"
        ));
    }
}

/// The utility types whose bounds in TypeScript's text are wider than the
/// prelude's: `Omit<T, K extends keyof any>` (upstream `string | number`),
/// `Parameters` and `ReturnType` over `(...args: any) => any` (upstream
/// `(...args: never[]) => unknown`), which accept the same function types.
const WIDER_UTILITY_BOUNDS: [&str; 3] = ["Omit", "Parameters", "ReturnType"];

/// Lowers the rendered declaration of one entry and compares it.
fn round_trip_entry(
    lowerer: &mut Lowerer<'_, '_, '_, '_>,
    declaration: Node,
    entry: &Entry<'_>,
    label: &str,
    problems: &mut Vec<String>,
) {
    let ast = lowerer.ast;
    match entry.symbol {
        Symbol::Namespace(_) => {}
        Symbol::Value(value) => match &value.kind {
            // Each rendered declaration of a function is one of its
            // signatures, in order: its own, then its overloads (INT-091).
            ValueKind::Function { .. } => {
                let position = lowerer.function_declaration_position(declaration);
                let signatures = value.kind.function_signatures().unwrap_or_default();
                let Some(signature) = signatures.get(position) else {
                    problems.push(format!("{label}: no signature {position}"));
                    return;
                };
                let lowered = lowerer.signature(declaration);
                let expected = (
                    signature.generics.clone(),
                    expected_params(&signature.params),
                    signature.ret.clone(),
                    signature.predicate.clone(),
                );
                compare(problems, label, "function", &lowered, &expected);
            }
            ValueKind::Const { ty, .. } | ValueKind::Let { ty, .. } => {
                let lowered = lowerer.type_of_node(declaration.type_(ast));
                compare(problems, label, "type", &lowered, ty);
            }
        },
        Symbol::Type(symbol) => match &symbol.kind {
            TypeKind::Alias { generics, ty, .. } => {
                if declaration.kind(ast) == SyntaxKind::InterfaceDeclaration {
                    // A read-only collection's view (`internal`): the type of
                    // a reference to it with its own parameters.
                    let view = lowerer.checker.get_symbol_of_declaration(declaration);
                    let declared = lowerer.checker.get_declared_type_of_symbol(view);
                    let lowered = lowerer.lower(declared);
                    compare(problems, label, "view", &lowered, ty);
                    return;
                }
                if super::internal::is_utility_alias(&symbol.name, symbol) {
                    // TypeScript's text in the prelude alias's place
                    // (`internal`): a reference to it with its own
                    // parameters is the application the prelude declares,
                    // and its bounds are the prelude's but where
                    // TypeScript's are wider (D-111, D-127).
                    let names = declaration
                        .type_parameters(ast)
                        .iter()
                        .map(|parameter| text_of_name(ast, parameter))
                        .collect::<Vec<_>>();
                    compare(problems, label, "generics", &names, &generics.names);
                    if !WIDER_UTILITY_BOUNDS.contains(&symbol.name.as_str()) {
                        let lowered_generics = lowerer.type_parameters(declaration);
                        compare(problems, label, "bounds", &lowered_generics, generics);
                    }
                    let alias = lowerer.checker.get_symbol_of_declaration(declaration);
                    let parameters = lowerer
                        .checker
                        .get_local_type_parameters_of_class_or_interface_or_type_alias(alias);
                    lowerer.expanding.push(alias);
                    let applied =
                        lowerer
                            .checker
                            .get_type_alias_instantiation(alias, &parameters, None);
                    let lowered = lowerer.lower(applied);
                    lowerer.expanding.pop();
                    compare(problems, label, "application", &lowered, ty);
                    return;
                }
                let lowered_generics = lowerer.type_parameters(declaration);
                compare(problems, label, "generics", &lowered_generics, generics);
                let symbol_id = lowerer.checker.get_symbol_of_declaration(declaration);
                lowerer.expanding.push(symbol_id);
                let t = lowerer
                    .checker
                    .get_type_from_type_node(declaration.type_(ast));
                let lowered = lowerer.lower_structure(t);
                lowerer.expanding.pop();
                compare(problems, label, "alias body", &lowered, ty);
            }
            TypeKind::Interface {
                generics,
                methods,
                call,
                construct,
                properties,
                index,
                ..
            } => {
                let mut lowered_generics = lowerer.type_parameters(declaration);
                if symbol.name == super::render::ITERABLE {
                    // The two the pin's protocol adds (`render`) are unused.
                    for added in lowered_generics.names.split_off(1) {
                        lowered_generics.constraints.remove(&added);
                    }
                }
                compare(problems, label, "generics", &lowered_generics, generics);
                // A method's signatures, its overloads after its own.
                let mut lowered_methods: BTreeMap<String, Vec<(bool, Lowered)>> = BTreeMap::new();
                let mut lowered_properties = BTreeMap::new();
                let mut lowered_index = None;
                let mut lowered_calls = Vec::new();
                let mut lowered_constructs = Vec::new();
                for member in declaration.members(ast).iter() {
                    match member.kind(ast) {
                        SyntaxKind::PropertySignature => {
                            let name = text_of_name(ast, member);
                            let ty = lowerer.type_of_node(member.type_(ast));
                            lowered_properties.insert(
                                name,
                                (
                                    ty,
                                    has_readonly(ast, member),
                                    member.question_token(ast).is_some(),
                                ),
                            );
                        }
                        SyntaxKind::MethodSignature => {
                            let name = text_of_name(ast, member);
                            let optional = member.question_token(ast).is_some();
                            let signature = (optional, lowerer.signature(member));
                            lowered_methods.entry(name).or_default().push(signature);
                        }
                        SyntaxKind::CallSignature => lowered_calls.push(lowerer.signature(member)),
                        SyntaxKind::ConstructSignature => {
                            lowered_constructs.push(lowerer.signature(member));
                        }
                        SyntaxKind::IndexSignature => {
                            let key_parameter =
                                member.parameters(ast).iter().next().expect("a key");
                            let key = lowerer.type_of_node(key_parameter.type_(ast));
                            lowered_index = Some(IndexSignature {
                                string_keyof_includes_number: key == Type::String,
                                key: Box::new(key),
                                value: Box::new(lowerer.type_of_node(member.type_(ast))),
                                readonly: has_readonly(ast, member),
                            });
                        }
                        other => problems.push(format!("{label}: unexpected member {other:?}")),
                    }
                }
                // The call and construct signatures, each with its overloads
                // in their order (SUB-1524).
                let signatures = |sig: &Option<MethodSig>| -> Vec<Lowered> {
                    sig.iter()
                        .flat_map(MethodSig::signatures)
                        .map(|signature| expected_method(&signature))
                        .collect()
                };
                compare(
                    problems,
                    label,
                    "call signatures",
                    &lowered_calls,
                    &signatures(call),
                );
                compare(
                    problems,
                    label,
                    "construct signatures",
                    &lowered_constructs,
                    &signatures(construct),
                );
                // A method upstream's checker types is the internal file's.
                let expected_methods: BTreeMap<String, Vec<(bool, Lowered)>> = methods
                    .iter()
                    .filter(|(name, _)| {
                        entry.package != submilli_front_end::mangle::PRELUDE_PACKAGE
                            || !super::render::is_checker_typed(&symbol.name, name)
                    })
                    .map(|(name, sig)| {
                        let signatures = sig
                            .signatures()
                            .map(|signature| (sig.optional, expected_method(&signature)))
                            .collect();
                        (name.clone(), signatures)
                    })
                    .collect();
                compare(
                    problems,
                    label,
                    "methods",
                    &lowered_methods,
                    &expected_methods,
                );
                let expected_properties: BTreeMap<String, (Type, bool, bool)> = properties
                    .iter()
                    .map(
                        |(
                            name,
                            PropertySig {
                                ty,
                                readonly,
                                optional,
                                ..
                            },
                        )| {
                            (name.clone(), (ty.clone(), *readonly, *optional))
                        },
                    )
                    .collect();
                compare(
                    problems,
                    label,
                    "properties",
                    &lowered_properties,
                    &expected_properties,
                );
                compare(problems, label, "index", &lowered_index, index);
            }
            TypeKind::Class {
                generics,
                fields,
                methods,
                method_visibility,
                accessors,
                constructor,
                constructor_visibility,
                statics,
                static_visibility,
                static_fields,
                static_accessors,
                extends,
                ..
            } => {
                // A class beside a value of its name, rendered as
                // TypeScript's library declares one (`interface RegExp`
                // beside `declare var RegExp: RegExpConstructor`, `render`'s
                // `class_interface`): its instance's members.
                if declaration.kind(ast) == SyntaxKind::InterfaceDeclaration {
                    round_trip_class_interface(lowerer, declaration, symbol, label, problems);
                    return;
                }
                let lowered_generics = lowerer.type_parameters(declaration);
                compare(problems, label, "generics", &lowered_generics, generics);
                let accessor_names: Vec<&str> = accessors
                    .iter()
                    .map(|accessor| match accessor {
                        submilli_front_end::AccessorSig::Getter { name, .. }
                        | submilli_front_end::AccessorSig::Setter { name, .. } => name.as_str(),
                    })
                    .collect();
                let mut lowered_fields = BTreeMap::new();
                let mut lowered_statics = BTreeMap::new();
                let mut lowered_static_fields = BTreeMap::new();
                let mut lowered_methods = BTreeMap::new();
                let mut lowered_constructor = None;
                let mut lowered_accessors: Vec<(String, &str, Type, Visibility)> = Vec::new();
                let mut lowered_static_accessors: Vec<(String, &str, Type, Visibility)> =
                    Vec::new();
                for member in declaration.members(ast).iter() {
                    let name = || text_of_name(ast, member);
                    let visibility = modifier_visibility(ast, member);
                    let is_static = has_modifier(ast, member, SyntaxKind::StaticKeyword);
                    match member.kind(ast) {
                        SyntaxKind::Constructor => {
                            let (_, params, _, _) = lowerer.signature(member);
                            lowered_constructor = Some((params, visibility));
                        }
                        SyntaxKind::PropertyDeclaration => {
                            let ty = lowerer.type_of_node(member.type_(ast));
                            let field = (
                                ty,
                                visibility,
                                has_readonly(ast, member),
                                member.question_token(ast).is_some(),
                                has_modifier(ast, member, SyntaxKind::AbstractKeyword),
                            );
                            if is_static {
                                lowered_static_fields.insert(name(), field);
                            } else {
                                lowered_fields.insert(name(), field);
                            }
                        }
                        // A bodyless optional method is a field (`FieldSig.method`).
                        SyntaxKind::MethodDeclaration
                            if !is_static && member.question_token(ast).is_some() =>
                        {
                            let ty = lowerer.function_type(member);
                            lowered_fields.insert(name(), (ty, visibility, false, true, false));
                        }
                        // An overloaded method's first signature is its
                        // `MethodSig`'s own (the overloads follow it).
                        SyntaxKind::MethodDeclaration => {
                            let sig = lowerer.signature(member);
                            let table = if is_static {
                                &mut lowered_statics
                            } else {
                                &mut lowered_methods
                            };
                            table.entry(name()).or_insert((visibility, sig));
                        }
                        SyntaxKind::GetAccessor => {
                            let ty = lowerer.type_of_node(member.type_(ast));
                            let table = if is_static {
                                &mut lowered_static_accessors
                            } else {
                                &mut lowered_accessors
                            };
                            table.push((name(), "get", ty, visibility));
                        }
                        SyntaxKind::SetAccessor => {
                            let parameter = member.parameters(ast).iter().next().expect("a value");
                            let ty = lowerer.type_of_node(parameter.type_(ast));
                            let table = if is_static {
                                &mut lowered_static_accessors
                            } else {
                                &mut lowered_accessors
                            };
                            table.push((name(), "set", ty, visibility));
                        }
                        other => problems.push(format!("{label}: unexpected member {other:?}")),
                    }
                }
                let expected_constructor =
                    Some((expected_params(constructor), *constructor_visibility));
                compare(
                    problems,
                    label,
                    "constructor",
                    &lowered_constructor,
                    &expected_constructor,
                );
                let expected_fields: BTreeMap<String, (Type, Visibility, bool, bool, bool)> =
                    fields
                        .iter()
                        .filter(|(name, _)| !accessor_names.contains(&name.as_str()))
                        // Neither a private name nor an internal slot
                        // (SUB-2592) is rendered (`render`).
                        .filter(|(name, sig)| {
                            !sig.private_name
                                && !submilli_front_end::package_declaration::is_internal_slot(
                                    symbol.mangled_name.as_str(),
                                    name,
                                    sig,
                                )
                        })
                        .map(|(name, sig)| {
                            (
                                name.clone(),
                                (
                                    sig.ty.clone(),
                                    sig.visibility,
                                    sig.readonly,
                                    sig.optional,
                                    sig.abstract_property,
                                ),
                            )
                        })
                        .collect();
                compare(problems, label, "fields", &lowered_fields, &expected_fields);
                // A class of an abstract property is declared abstract
                // (CD-023).
                compare(
                    problems,
                    label,
                    "abstract",
                    &has_modifier(ast, declaration, SyntaxKind::AbstractKeyword),
                    &fields.values().any(|sig| sig.abstract_property),
                );
                let visibility = |table: &BTreeMap<String, submilli_front_end::Visibility>,
                                  name: &str| {
                    table.get(name).copied().unwrap_or_default()
                };
                let expected_methods: BTreeMap<String, (Visibility, Lowered)> = methods
                    .iter()
                    .map(|(name, sig)| {
                        (
                            name.clone(),
                            (visibility(method_visibility, name), expected_method(sig)),
                        )
                    })
                    .collect();
                compare(
                    problems,
                    label,
                    "methods",
                    &lowered_methods,
                    &expected_methods,
                );
                let expected_statics: BTreeMap<String, (Visibility, Lowered)> = statics
                    .iter()
                    .map(|(name, sig)| {
                        (
                            name.clone(),
                            (visibility(static_visibility, name), expected_method(sig)),
                        )
                    })
                    .collect();
                compare(
                    problems,
                    label,
                    "statics",
                    &lowered_statics,
                    &expected_statics,
                );
                let expected_static_fields: BTreeMap<String, (Type, Visibility, bool, bool, bool)> =
                    static_fields
                        .iter()
                        .map(|(name, sig)| {
                            (
                                name.clone(),
                                (
                                    sig.ty.clone(),
                                    sig.visibility,
                                    sig.readonly,
                                    sig.optional,
                                    sig.abstract_property,
                                ),
                            )
                        })
                        .collect();
                compare(
                    problems,
                    label,
                    "static fields",
                    &lowered_static_fields,
                    &expected_static_fields,
                );
                // The base the checker computes from the `extends` value.
                let class_symbol = lowerer.checker.get_symbol_of_declaration(declaration);
                let declared = lowerer.checker.get_declared_type_of_symbol(class_symbol);
                let lowered_extends = lowerer
                    .checker
                    .get_base_types(declared)
                    .first()
                    .copied()
                    .map(|base| match lowerer.lower(base) {
                        Type::ClassRef { mangled, args, .. } => ClassExtends {
                            parent: mangled,
                            args,
                        },
                        other => panic!("{label}: extends {other:?}"),
                    });
                compare(problems, label, "extends", &lowered_extends, extends);
                // An accessor's visibility is its property's.
                let mut expected_accessors: Vec<(String, &str, Type, Visibility)> = accessors
                    .iter()
                    .map(|accessor| {
                        let (name, kind, ty) = match accessor {
                            submilli_front_end::AccessorSig::Getter { name, ret_ty, .. } => {
                                (name, "get", ret_ty.clone())
                            }
                            submilli_front_end::AccessorSig::Setter { name, param, .. } => {
                                (name, "set", param.ty.clone())
                            }
                        };
                        let visibility = fields
                            .get(name)
                            .map_or(Visibility::Public, |field| field.visibility);
                        (name.clone(), kind, ty, visibility)
                    })
                    .collect();
                expected_accessors.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
                lowered_accessors.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
                let summary =
                    |list: &[(String, &str, Type, Visibility)]| -> Vec<(String, Type, Visibility)> {
                        list.iter()
                            .map(|(name, kind, ty, visibility)| {
                                (format!("{kind} {name}"), ty.clone(), *visibility)
                            })
                            .collect()
                    };
                compare(
                    problems,
                    label,
                    "accessors",
                    &summary(&lowered_accessors),
                    &summary(&expected_accessors),
                );
                // Each static accessor's half with its own visibility
                // (CD-038); a private name's is not rendered.
                let mut expected_static_accessors: Vec<(String, &str, Type, Visibility)> =
                    static_accessors
                        .iter()
                        .filter(|half| !half.accessor.private_name())
                        .map(|half| {
                            let (name, kind, ty) = match &half.accessor {
                                submilli_front_end::AccessorSig::Getter {
                                    name, ret_ty, ..
                                } => (name, "get", ret_ty.clone()),
                                submilli_front_end::AccessorSig::Setter { name, param, .. } => {
                                    (name, "set", param.ty.clone())
                                }
                            };
                            (name.clone(), kind, ty, half.visibility)
                        })
                        .collect();
                expected_static_accessors.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
                lowered_static_accessors.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
                compare(
                    problems,
                    label,
                    "static accessors",
                    &summary(&lowered_static_accessors),
                    &summary(&expected_static_accessors),
                );
            }
            TypeKind::NumberEnum { variants, .. } => {
                let lowered: Vec<(String, f64)> = declaration
                    .members(ast)
                    .iter()
                    .map(|member| {
                        let value = match lowerer.checker.get_enum_member_value(member).value {
                            Some(crate::checker::LiteralValue::Number(number)) => number.0,
                            other => panic!("{label}: {other:?}"),
                        };
                        (text_of_name(ast, member), value)
                    })
                    .collect();
                let same = lowered.len() == variants.len()
                    && lowered
                        .iter()
                        .zip(variants)
                        .all(|((a, x), (b, y))| a == b && x.to_bits() == y.to_bits());
                if !same {
                    problems.push(format!("{label}: variants {lowered:?} != {variants:?}"));
                }
            }
            TypeKind::StringEnum { variants, .. } => {
                let lowered: Vec<(String, String)> = declaration
                    .members(ast)
                    .iter()
                    .map(|member| {
                        let value = match lowerer.checker.get_enum_member_value(member).value {
                            Some(crate::checker::LiteralValue::String(text)) => literal_text(&text),
                            other => panic!("{label}: {other:?}"),
                        };
                        (text_of_name(ast, member), value)
                    })
                    .collect();
                if lowered != *variants {
                    problems.push(format!("{label}: variants {lowered:?} != {variants:?}"));
                }
            }
        },
    }
}

/// Every rendered declaration of `declarations` (the prelude among them),
/// round-tripped; the problems, one line each.
fn round_trip(declarations: &[&PackageDeclaration]) -> (usize, Vec<String>) {
    round_trip_with(declarations, &[])
}

/// [`round_trip`] with type-only `transitive` packages.
fn round_trip_with(
    declarations: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> (usize, Vec<String>) {
    let scope = GlobalScope::new(declarations, transitive).unwrap();
    // The loader adds the library to a program of at least one root file.
    let script = crate::sources::SourceModule {
        path: crate::front_end::SCRIPT_PATH,
        file: submilli_front_end::FileId(0),
        text: "export {};",
        edits: &[],
    };
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::default(), &scope);
    let options = program_options(&[script], Library::Declarations(&scope), &resolution).unwrap();
    let program: Program = boundary::load_program(options).unwrap();
    let ast = program.ast();
    let mut pool = CheckerPool::new(&program);
    let checker = pool.checker();
    let mut files = BTreeMap::new();
    for file in program::source_files(&program) {
        let name = crate::frontend::diagnosticwriter::FileLike::Source(file).file_name(ast);
        if let Some(index) = scope.file_index(&name) {
            files.insert(file, index);
        }
    }
    assert_eq!(
        files.len(),
        scope.files().len(),
        "every rendered file is loaded: {:?}",
        program::source_files(&program)
            .into_iter()
            .map(
                |file| crate::frontend::diagnosticwriter::FileLike::Source(file)
                    .file_name(ast)
                    .to_string()
            )
            .collect::<Vec<_>>()
    );
    let mut lowerer = Lowerer {
        scope: &scope,
        ast,
        checker,
        files: files.clone(),
        expanding: Vec::new(),
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut problems = Vec::new();
    for (&root, &index) in &files {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some((path, meaning)) = path_of(ast, node) else {
                continue;
            };
            let Some(entry) = scope.entries().at(index, &path, meaning) else {
                continue;
            };
            seen.insert((index, path.clone(), meaning));
            let label = format!("{} {}", entry.package, path.join("."));
            round_trip_entry(&mut lowerer, node, entry, &label, &mut problems);
        }
    }
    for (key, entry) in scope.entries().iter() {
        let (_, path, _) = &key;
        if !seen.contains(&key) {
            problems.push(format!(
                "{} {}: no rendered declaration",
                entry.package,
                path.join(".")
            ));
        }
    }
    (seen.len(), problems)
}

/// The entries of the runtime's declarations (the prelude's globals and
/// namespaces, the host packages' globals and modules, the standard
/// library's modules): a rendered declaration with no entry, or an entry
/// with no declaration, changes the count. 263 at `ecfff0c7`; the prelude
/// at `88625380` adds its 15 utility aliases and `MissingValueError`,
/// `b13b1727` none, `aa40a204` the module `submilli:cost` (SUB-2205), and
/// `3f7ba121` the utility alias `FlatArray` (SUB-2203) and the prelude's
/// `Function` and `JSON` (SUB-2202), which the global scope holds hidden
/// (the internal file declares the global ones); `00c48549` none, and
/// `fe70ef28` the interface `submilli:llm#Prompt`, and `a9c910fb` the
/// module `submilli:human` (SUB-2337: `ask` and its eight types) and the
/// prelude's class `NoAnswerError`; `465e9495` the module `submilli:ws`
/// (`exchange` and its five types, three of them aliases each with an
/// entry of its alias namespace) and `submilli:human`'s `Answers`,
/// `AnswerValue` (an alias, with its alias namespace's entry),
/// `ChoiceAnswerValue` and `TextAnswerValue` (SUB-2494); `4df3e80e`
/// takes away four: `Map` and `Set` are classes (SUB-489), which are
/// their own values, so the values `Map` and `Set` and their constructor
/// interfaces `MapConstructor` and `SetConstructor` are gone; `e319ffe7`
/// adds `submilli:human`'s `DismissCondition` and `DismissParamValue` (an
/// alias, with its alias namespace's entry; SUB-2700); `f354577a` the
/// module `submilli:csv`, its five functions and three types (SUB-2804;
/// and the prelude's value `Date`, SUB-2807, since INT-155: its type
/// `DateConstructor` was an entry before, a hidden one); `9552962d` the
/// five interfaces of the options of `Temporal`'s `toString` (SUB-2952).
const RUNTIME_ENTRIES: usize = 324;

/// The entries of the alias namespaces the kitchen package's aliases add
/// (`Keys`, bounded, among them).
const ALIAS_NAMESPACE_ENTRIES: usize = 3;

#[test]
fn every_prelude_and_stdlib_declaration_round_trips_through_the_checker() {
    let runtime = RuntimeDeclarations::read().unwrap();
    let (count, problems) = round_trip(&runtime.packages());
    // The prelude's globals and namespaces, the host packages (globals and
    // modules) and the standard library's modules.
    assert_eq!(
        count, RUNTIME_ENTRIES,
        "the entries of the runtime declarations"
    );
    assert!(
        problems.is_empty(),
        "{} of {count} entries differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// A package with every form a caller's declaration can hold that the
/// runtime's do not: enums and their members, a recursive alias, a template
/// literal, literal types, `never` and `object`, optional and read-only
/// tuples, a function type with a predicate and a rest parameter, objects
/// with a method field and with mapped and signature indexes, a class with
/// a transitive parent, private, protected (CD-006), static,
/// optional-method and accessor members, a type of another module, a value named by a reserved word, a
/// namespace, and a type that shadows a global it also names.
fn kitchen() -> (PackageDeclaration, PackageDeclaration) {
    use submilli_front_end::types::EnumMember;
    use submilli_front_end::{
        AccessorSig, Dispatch, FieldSig, FileId, NamespaceSymbol, Span, TypeSymbol, ValueSymbol,
    };
    const KITCHEN: &str = "@acme/kitchen";
    const BASE: &str = "@acme/base";
    let mangled =
        |package: &str, name: &str| submilli_front_end::mangle::package_symbol(package, name);
    let span = Span::at(FileId(0));
    let reference = |package: &str, name: &str, args: Vec<Type>| Type::InterfaceRef {
        mangled: mangled(package, name),
        package: Package(package.to_string()),
        name: name.to_string(),
        args,
    };
    let class_ref = |package: &str, name: &str, args: Vec<Type>| Type::ClassRef {
        mangled: mangled(package, name),
        package: Package(package.to_string()),
        name: name.to_string(),
        args,
    };
    let property = |ty: Type, readonly: bool, optional: bool| PropertySig {
        ty,
        readonly,
        optional,
        intrinsic: false,
        doc: None,
    };
    let interface = |package: &str,
                     name: &str,
                     properties: Vec<(&str, PropertySig)>,
                     methods: Vec<(&str, MethodSig)>| TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: span,
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            properties: properties
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    };
    let field =
        |ty: Type, visibility: Visibility, readonly: bool, optional: bool, method: bool| FieldSig {
            private_name: false,
            ty,
            visibility,
            readonly,
            optional,
            method,
            over_prototype: false,
            abstract_property: false,
            inherited_from: None,
            doc: None,
        };
    let method = |generics: Vec<&str>, params: Vec<Param>, ret: Type| MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::unconstrained(
            generics.into_iter().map(str::to_string).collect(),
        ),
        params,
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let function = |name: &str, generics: Vec<&str>, params: Vec<Param>, ret: Type| ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(KITCHEN, name),
        declaration_span: span,
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::unconstrained(
                generics.into_iter().map(str::to_string).collect(),
            ),
            params,
            ret,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    };
    let rest = |name: &str, ty: Type| Param {
        name: name.to_string(),
        ty,
        default: None,
        optional: false,
        rest: true,
    };
    let optional = |name: &str, ty: Type| Param {
        name: name.to_string(),
        ty,
        default: None,
        optional: true,
        rest: false,
    };

    let mut base = PackageDeclaration::with_package(BASE);
    base.types.insert(
        "Base".to_string(),
        TypeSymbol {
            name: "Base".to_string(),
            mangled_name: mangled(BASE, "Base"),
            declaration_span: span,
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: BTreeMap::from([(
                    "id".to_string(),
                    field(Type::String, Visibility::Public, true, false, false),
                )]),
                narrowing_checks: BTreeMap::new(),
                methods: BTreeMap::new(),
                method_visibility: BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: Visibility::Public,
                statics: BTreeMap::new(),
                static_visibility: BTreeMap::new(),
                static_fields: BTreeMap::new(),
                extends: None,
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
            type_only: false,
        },
    );

    let mut kitchen = PackageDeclaration::with_package(KITCHEN);
    let color = Type::StringEnum {
        mangled: mangled(KITCHEN, "Color"),
        package: Package(KITCHEN.to_string()),
        name: "Color".to_string(),
        member: Some(EnumMember::new("Red", "red".to_string(), 3)),
    };
    let level = Type::NumberEnum {
        mangled: mangled(KITCHEN, "Level"),
        package: Package(KITCHEN.to_string()),
        name: "Level".to_string(),
        member: None,
    };
    kitchen.types.insert(
        "Color".to_string(),
        TypeSymbol {
            name: "Color".to_string(),
            mangled_name: mangled(KITCHEN, "Color"),
            declaration_span: span,
            kind: TypeKind::StringEnum {
                variants: vec![
                    ("Red".to_string(), "red".to_string()),
                    ("Blue".to_string(), "blue".to_string()),
                    ("my-key".to_string(), "mine".to_string()),
                ],
                doc: None,
            },
            type_only: false,
        },
    );
    kitchen.types.insert(
        "Level".to_string(),
        TypeSymbol {
            name: "Level".to_string(),
            mangled_name: mangled(KITCHEN, "Level"),
            declaration_span: span,
            kind: TypeKind::NumberEnum {
                variants: vec![("Low".to_string(), 1.0), ("High".to_string(), 2.5)],
                doc: None,
            },
            type_only: false,
        },
    );
    let tree_ref = Type::AliasRef {
        mangled: mangled(KITCHEN, "Tree"),
        package: Package(KITCHEN.to_string()),
        name: "Tree".to_string(),
        args: Vec::new(),
    };
    kitchen.types.insert(
        "Tree".to_string(),
        TypeSymbol {
            name: "Tree".to_string(),
            mangled_name: mangled(KITCHEN, "Tree"),
            declaration_span: span,
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::Object {
                    more_indexes: Vec::new(),
                    fields: BTreeMap::from([
                        (
                            "value".to_string(),
                            ObjectField {
                                ty: Type::Number,
                                optional: false,
                                readonly: false,
                                method: false,
                            },
                        ),
                        (
                            "children".to_string(),
                            ObjectField {
                                ty: Type::Array(Box::new(tree_ref)),
                                optional: false,
                                readonly: false,
                                method: false,
                            },
                        ),
                    ]),
                    index: None,
                },
                doc: None,
            },
            type_only: false,
        },
    );
    kitchen.types.insert(
        "Id".to_string(),
        TypeSymbol {
            name: "Id".to_string(),
            mangled_name: mangled(KITCHEN, "Id"),
            declaration_span: span,
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::TemplateLiteral {
                    parts: vec!["user-".to_string(), "/`${x}".to_string()],
                    substitutions: vec![Type::Number],
                },
                doc: None,
            },
            type_only: false,
        },
    );
    kitchen.types.insert(
        "Map".to_string(),
        interface(
            KITCHEN,
            "Map",
            vec![("size", property(Type::String, false, false))],
            Vec::new(),
        ),
    );
    kitchen.runtime_types.insert(
        "Secret".to_string(),
        interface(
            KITCHEN,
            "Secret",
            vec![("code", property(Type::Number, true, false))],
            Vec::new(),
        ),
    );
    kitchen.types.insert(
        "Shape".to_string(),
        interface(
            KITCHEN,
            "Shape",
            vec![
                (
                    "kind",
                    property(
                        Type::union(vec![
                            Type::StringLiteral("circle".to_string()),
                            Type::StringLiteral("sq\"uare\u{2028}".to_string()),
                        ]),
                        true,
                        false,
                    ),
                ),
                (
                    "big",
                    property(Type::BigIntLiteral("-12".to_string()), false, false),
                ),
                (
                    "n",
                    property(Type::NumberLiteral(LiteralF64(1.5)), false, true),
                ),
                ("nothing", property(Type::Never, false, false)),
                ("object", property(Type::NonPrimitive, false, false)),
                (
                    "pair",
                    property(
                        Type::Tuple(TupleType {
                            variadic: None,
                            elements: vec![
                                Type::String,
                                Type::union(vec![Type::Number, Type::Undefined]),
                            ],
                            optional: 1,
                        }),
                        false,
                        false,
                    ),
                ),
                (
                    "frozen",
                    property(
                        Type::Readonly(Box::new(Type::Tuple(TupleType {
                            variadic: None,
                            elements: vec![Type::Boolean],
                            optional: 0,
                        }))),
                        false,
                        false,
                    ),
                ),
                (
                    "check",
                    property(
                        Type::Function {
                            generics: GenericParameters::default(),
                            params: vec![Type::Unknown, Type::Array(Box::new(Type::Unknown))],
                            optional: 0,
                            ret: Box::new(Type::Boolean),
                            predicate: Some(Box::new(TypePredicate {
                                kind: submilli_front_end::PredicateKind::Guard,
                                parameter_index: 0,
                                asserted_type: Type::String,
                                subject: submilli_front_end::PredicateSubject::Parameter,
                            })),
                            has_rest: true,
                        },
                        false,
                        false,
                    ),
                ),
                (
                    "record",
                    property(
                        Type::Object {
                            more_indexes: Vec::new(),
                            fields: BTreeMap::from([(
                                "get".to_string(),
                                ObjectField {
                                    ty: Type::Function {
                                        generics: GenericParameters::default(),
                                        params: vec![Type::String],
                                        optional: 0,
                                        ret: Box::new(Type::Unknown),
                                        predicate: None,
                                        has_rest: false,
                                    },
                                    optional: false,
                                    readonly: false,
                                    method: true,
                                },
                            )]),
                            index: Some(IndexSignature {
                                string_keyof_includes_number: false,
                                key: Box::new(Type::String),
                                value: Box::new(Type::Number),
                                readonly: true,
                            }),
                        },
                        false,
                        false,
                    ),
                ),
                (
                    "dict",
                    property(
                        Type::Object {
                            more_indexes: Vec::new(),
                            fields: BTreeMap::new(),
                            index: Some(IndexSignature {
                                string_keyof_includes_number: true,
                                key: Box::new(Type::String),
                                value: Box::new(Type::Boolean),
                                readonly: false,
                            }),
                        },
                        false,
                        false,
                    ),
                ),
                ("color", property(color, false, false)),
                (
                    "odd",
                    property(
                        Type::StringEnum {
                            mangled: mangled(KITCHEN, "Color"),
                            package: Package(KITCHEN.to_string()),
                            name: "Color".to_string(),
                            member: Some(EnumMember::new("my-key", "mine".to_string(), 3)),
                        },
                        false,
                        false,
                    ),
                ),
                ("level", property(level, false, false)),
                (
                    "local",
                    property(reference(KITCHEN, "Map", Vec::new()), false, false),
                ),
                (
                    "global",
                    // (A class since SUB-489.)
                    property(
                        Type::ClassRef {
                            mangled: submilli_front_end::mangle::prelude("Map"),
                            package: Package::prelude(),
                            name: "Map".to_string(),
                            args: vec![Type::String, Type::Number],
                        },
                        false,
                        false,
                    ),
                ),
                (
                    "hidden",
                    property(reference(KITCHEN, "Secret", Vec::new()), false, false),
                ),
                (
                    "tree",
                    property(
                        Type::AliasRef {
                            mangled: mangled(KITCHEN, "Tree"),
                            package: Package(KITCHEN.to_string()),
                            name: "Tree".to_string(),
                            args: Vec::new(),
                        },
                        false,
                        false,
                    ),
                ),
            ],
            vec![(
                "describe",
                MethodSig {
                    optional: true,
                    ..method(
                        vec!["T"],
                        vec![
                            Param::new("x", Type::TypeVar("T".to_string())),
                            rest("rest", Type::Array(Box::new(Type::String))),
                        ],
                        Type::String,
                    )
                },
            )],
        ),
    );
    let widget_t = Type::TypeVar("T".to_string());
    kitchen.types.insert(
        "Widget".to_string(),
        TypeSymbol {
            name: "Widget".to_string(),
            mangled_name: mangled(KITCHEN, "Widget"),
            declaration_span: span,
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::unconstrained(vec!["T".to_string()]),
                fields: BTreeMap::from([
                    (
                        "value".to_string(),
                        field(widget_t.clone(), Visibility::Public, false, false, false),
                    ),
                    (
                        "secret".to_string(),
                        field(Type::Number, Visibility::Private, true, false, false),
                    ),
                    (
                        "maybe".to_string(),
                        field(Type::Number, Visibility::Public, false, true, false),
                    ),
                    (
                        "callback".to_string(),
                        field(
                            Type::Function {
                                generics: GenericParameters::default(),
                                params: Vec::new(),
                                optional: 0,
                                ret: Box::new(Type::Void),
                                predicate: None,
                                has_rest: false,
                            },
                            Visibility::Public,
                            false,
                            true,
                            true,
                        ),
                    ),
                    (
                        "label".to_string(),
                        field(Type::String, Visibility::Private, false, false, false),
                    ),
                    (
                        "shared".to_string(),
                        field(Type::Number, Visibility::Protected, false, false, false),
                    ),
                    (
                        "size".to_string(),
                        field(Type::Number, Visibility::Protected, false, false, false),
                    ),
                ]),
                narrowing_checks: BTreeMap::new(),
                methods: BTreeMap::from([
                    (
                        "run".to_string(),
                        method(
                            Vec::new(),
                            vec![optional("times", Type::Number)],
                            Type::Void,
                        ),
                    ),
                    (
                        "reset".to_string(),
                        method(Vec::new(), Vec::new(), Type::Void),
                    ),
                ]),
                method_visibility: BTreeMap::from([
                    ("run".to_string(), Visibility::Private),
                    ("reset".to_string(), Visibility::Protected),
                ]),
                accessors: vec![
                    AccessorSig::Getter {
                        abstract_member: false,
                        private_name: false,
                        name: "label".to_string(),
                        ret_ty: Type::String,
                    },
                    AccessorSig::Setter {
                        abstract_member: false,
                        private_name: false,
                        name: "label".to_string(),
                        param: Param::new("label", Type::String),
                    },
                    AccessorSig::Getter {
                        abstract_member: false,
                        private_name: false,
                        name: "size".to_string(),
                        ret_ty: Type::Number,
                    },
                ],
                constructor: vec![Param::new("value", widget_t)],
                constructor_visibility: Visibility::Public,
                statics: BTreeMap::from([(
                    "make".to_string(),
                    method(
                        vec!["U"],
                        vec![Param::new("v", Type::TypeVar("U".to_string()))],
                        class_ref(KITCHEN, "Widget", vec![Type::TypeVar("U".to_string())]),
                    ),
                )]),
                static_visibility: BTreeMap::new(),
                static_fields: BTreeMap::from([
                    (
                        "count".to_string(),
                        field(Type::Number, Visibility::Public, true, false, false),
                    ),
                    (
                        "made".to_string(),
                        field(Type::Number, Visibility::Protected, false, false, false),
                    ),
                ]),
                extends: Some(ClassExtends::plain(mangled(BASE, "Base"))),
                implements: Vec::new(),
                doc: None,
                // Static accessors' halves, each of its own visibility
                // (CD-038; a private name's is `class_forms`').
                static_accessors: [
                    ("total", true, Visibility::Public),
                    ("total", false, Visibility::Public),
                    ("limit", true, Visibility::Protected),
                ]
                .into_iter()
                .map(|(name, getter, visibility)| {
                    let accessor = if getter {
                        AccessorSig::Getter {
                            abstract_member: false,
                            private_name: false,
                            name: name.to_string(),
                            ret_ty: Type::Number,
                        }
                    } else {
                        AccessorSig::Setter {
                            abstract_member: false,
                            private_name: false,
                            name: name.to_string(),
                            param: Param::new("value", Type::Number),
                        }
                    };
                    let half = if getter { "<get>" } else { "<set>" };
                    submilli_front_end::StaticAccessorSig {
                        accessor,
                        function: submilli_front_end::mangle::static_member(
                            &mangled(KITCHEN, "Widget"),
                            &format!("{name}#{half}"),
                        ),
                        visibility,
                        inherited_from: None,
                        reads_this: false,
                        doc: None,
                    }
                })
                .collect(),
            },
            type_only: false,
        },
    );
    // A protected constructor, and a protected static method with an
    // overload, each signature of it `protected static` (CD-006).
    let mut unit = method(Vec::new(), Vec::new(), Type::Number);
    unit.overloads.push(submilli_front_end::MethodOverload {
        generics: GenericParameters::default(),
        params: vec![Param::new("scale", Type::Number)],
        ret: Type::Number,
        predicate: None,
    });
    // An abstract property (CD-023), its class abstract, and a subclass's
    // field over the base's method (CD-022's `over_prototype`).
    let describe = Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::String),
        predicate: None,
        has_rest: false,
    };
    kitchen.types.insert(
        "Figure".to_string(),
        TypeSymbol {
            name: "Figure".to_string(),
            mangled_name: mangled(KITCHEN, "Figure"),
            declaration_span: span,
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: BTreeMap::from([
                    (
                        "area".to_string(),
                        FieldSig {
                            abstract_property: true,
                            ..field(Type::Number, Visibility::Public, true, false, false)
                        },
                    ),
                    (
                        "tag".to_string(),
                        field(Type::String, Visibility::Public, false, false, false),
                    ),
                ]),
                narrowing_checks: BTreeMap::new(),
                methods: BTreeMap::from([(
                    "describe".to_string(),
                    method(Vec::new(), Vec::new(), Type::String),
                )]),
                method_visibility: BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: Visibility::Public,
                statics: BTreeMap::new(),
                static_visibility: BTreeMap::new(),
                static_fields: BTreeMap::new(),
                extends: None,
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
            type_only: false,
        },
    );
    kitchen.types.insert(
        "Square".to_string(),
        TypeSymbol {
            name: "Square".to_string(),
            mangled_name: mangled(KITCHEN, "Square"),
            declaration_span: span,
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: BTreeMap::from([
                    (
                        "area".to_string(),
                        field(Type::Number, Visibility::Public, true, false, false),
                    ),
                    (
                        "describe".to_string(),
                        FieldSig {
                            over_prototype: true,
                            ..field(describe, Visibility::Public, false, false, false)
                        },
                    ),
                ]),
                narrowing_checks: BTreeMap::new(),
                methods: BTreeMap::new(),
                method_visibility: BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: Visibility::Public,
                statics: BTreeMap::new(),
                static_visibility: BTreeMap::new(),
                static_fields: BTreeMap::new(),
                extends: Some(ClassExtends::plain(mangled(KITCHEN, "Figure"))),
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
            type_only: false,
        },
    );
    kitchen.types.insert(
        "Guarded".to_string(),
        TypeSymbol {
            name: "Guarded".to_string(),
            mangled_name: mangled(KITCHEN, "Guarded"),
            declaration_span: span,
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: BTreeMap::new(),
                narrowing_checks: BTreeMap::new(),
                methods: BTreeMap::new(),
                method_visibility: BTreeMap::new(),
                accessors: Vec::new(),
                constructor: vec![Param::new("size", Type::Number)],
                constructor_visibility: Visibility::Protected,
                statics: BTreeMap::from([("unit".to_string(), unit)]),
                static_visibility: BTreeMap::from([("unit".to_string(), Visibility::Protected)]),
                static_fields: BTreeMap::new(),
                extends: None,
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
            type_only: false,
        },
    );
    kitchen.values.insert(
        "delete".to_string(),
        function(
            "delete",
            Vec::new(),
            vec![Param::new("id", Type::String)],
            Type::Void,
        ),
    );
    kitchen.values.insert(
        "make".to_string(),
        function(
            "make",
            vec!["T"],
            vec![Param::new("x", Type::TypeVar("T".to_string()))],
            class_ref(KITCHEN, "Widget", vec![Type::TypeVar("T".to_string())]),
        ),
    );
    kitchen.values.insert(
        "VERSION".to_string(),
        ValueSymbol {
            name: "VERSION".to_string(),
            mangled_name: mangled(KITCHEN, "VERSION"),
            declaration_span: span,
            kind: ValueKind::Const {
                ty: Type::String,
                doc: None,
            },
            type_only: false,
        },
    );
    kitchen.values.insert(
        "counter".to_string(),
        ValueSymbol {
            name: "counter".to_string(),
            mangled_name: mangled(KITCHEN, "counter"),
            declaration_span: span,
            kind: ValueKind::Let {
                ty: Type::Number,
                doc: None,
            },
            type_only: false,
        },
    );
    // Bounds (`GenericParameters`) and upstream's type operators:
    // `pick<T extends object, K extends keyof T>(object: T, key: K): T[K]`,
    // `type Keys<T extends object> = keyof T`, and an interface's bound named
    // by its method's (`Ranked<T extends number>#best<U extends T>`).
    let var = |name: &str| Type::TypeVar(name.to_string());
    let bounded = |pairs: &[(&str, Type)]| -> Box<BTreeMap<String, Type>> {
        Box::new(
            pairs
                .iter()
                .map(|(name, bound)| ((*name).to_string(), bound.clone()))
                .collect(),
        )
    };
    let mut pick = function(
        "pick",
        vec!["T", "K"],
        vec![Param::new("object", var("T")), Param::new("key", var("K"))],
        Type::indexed_access(var("T"), var("K")),
    );
    if let ValueKind::Function { generics, .. } = &mut pick.kind {
        generics.constraints = bounded(&[
            ("T", Type::NonPrimitive),
            ("K", Type::KeyOf(Box::new(var("T")))),
        ]);
    }
    kitchen.values.insert("pick".to_string(), pick);
    kitchen.types.insert(
        "Keys".to_string(),
        TypeSymbol {
            name: "Keys".to_string(),
            mangled_name: mangled(KITCHEN, "Keys"),
            declaration_span: span,
            kind: TypeKind::Alias {
                generics: GenericParameters {
                    names: vec!["T".to_string()],
                    constraints: bounded(&[("T", Type::NonPrimitive)]),
                    defaults: Box::default(),
                },
                ty: Type::KeyOf(Box::new(var("T"))),
                doc: None,
            },
            type_only: false,
        },
    );
    let mut best = method(
        vec!["U"],
        vec![Param::new("values", Type::Array(Box::new(var("U"))))],
        var("U"),
    );
    best.generics.constraints = bounded(&[("U", var("T"))]);
    let mut ranked = interface(KITCHEN, "Ranked", Vec::new(), vec![("best", best)]);
    if let TypeKind::Interface { generics, .. } = &mut ranked.kind {
        *generics = GenericParameters {
            names: vec!["T".to_string()],
            constraints: bounded(&[("T", Type::Number)]),
            defaults: Box::default(),
        };
    }
    kitchen.types.insert("Ranked".to_string(), ranked);
    let opts = interface(
        KITCHEN,
        "util.Opts",
        vec![("deep", property(Type::Boolean, false, true))],
        Vec::new(),
    );
    kitchen.types.insert("util.Opts".to_string(), opts.clone());
    // A type whose key is no identifier, and a namespace's type that names
    // it and a type of no package's surface (both hidden globals, D-108).
    kitchen.types.insert(
        "my-type".to_string(),
        interface(
            KITCHEN,
            "my-type",
            vec![("tag", property(Type::String, true, false))],
            Vec::new(),
        ),
    );
    let holder = interface(
        KITCHEN,
        "util.Holder",
        vec![
            (
                "mine",
                property(reference(KITCHEN, "my-type", Vec::new()), false, false),
            ),
            (
                "secret",
                property(reference(KITCHEN, "Secret", Vec::new()), false, false),
            ),
        ],
        Vec::new(),
    );
    kitchen
        .types
        .insert("util.Holder".to_string(), holder.clone());
    kitchen.namespaces.insert(
        "util".to_string(),
        NamespaceSymbol {
            name: "util".to_string(),
            mangled_prefix: mangled(KITCHEN, "util"),
            declaration_span: span,
            values: BTreeMap::from([(
                "twice".to_string(),
                function(
                    "twice",
                    Vec::new(),
                    vec![Param::new("n", Type::Number)],
                    Type::Number,
                ),
            )]),
            types: BTreeMap::from([("Opts".to_string(), opts), ("Holder".to_string(), holder)]),
            namespaces: BTreeMap::new(),
            doc: None,
        },
    );
    (kitchen, base)
}

#[test]
fn every_form_of_a_callers_declaration_round_trips_through_the_checker() {
    let runtime = RuntimeDeclarations::read().unwrap();
    let (kitchen, base) = kitchen();
    let mut packages = runtime.packages();
    packages.push(&kitchen);
    let (count, problems) = round_trip_with(&packages, &[&base]);
    // 18, `pick`, `Keys` and `Ranked` (INT-012), `Guarded` (CD-006), and
    // `Figure` and `Square` (CD-022, CD-023).
    let kitchen_entries = 24;
    assert_eq!(
        count,
        RUNTIME_ENTRIES + kitchen_entries + ALIAS_NAMESPACE_ENTRIES,
        "entries"
    );
    assert!(
        problems.is_empty(),
        "{} of {count} entries differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The diagnostics the pin reports in the rendered files when it checks
/// them by TypeScript's rules, by file name and message.
fn library_diagnostics(
    declarations: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Vec<(String, String)> {
    program_diagnostics(declarations, transitive, "export {};")
}

/// The diagnostics of the program of the script `text` over the rendered
/// files of `declarations`, by file.
fn program_diagnostics(
    declarations: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
    text: &str,
) -> Vec<(String, String)> {
    let scope = GlobalScope::new(declarations, transitive).unwrap();
    let script = crate::sources::SourceModule {
        path: crate::front_end::SCRIPT_PATH,
        file: submilli_front_end::FileId(0),
        text,
        edits: &[],
    };
    let options = crate::front_end::program_options_with(
        &[script],
        Library::Declarations(&scope),
        crate::prelude::CompilerOptions {
            skip_default_lib_check: crate::prelude::Tristate::False,
            ..crate::front_end::submilli_options()
        },
        &crate::modules::Resolution::new(crate::modules::Modules::default(), &scope),
    )
    .unwrap();
    boundary::check_program(options, |program, diagnostics| {
        let ast = program.ast();
        diagnostics
            .iter()
            .map(|diagnostic| {
                let file = if diagnostic.file.is_some() {
                    crate::frontend::diagnosticwriter::FileLike::Source(diagnostic.file)
                        .file_name(ast)
                        .to_string()
                } else {
                    String::new()
                };
                (
                    file,
                    crate::sources::text_of(&diagnostic.formatted_text_or_fail(ast)),
                )
            })
            .collect()
    })
    .unwrap()
}

#[test]
fn the_rendered_declarations_are_typescript() {
    // TypeScript rejects none of the runtime's declarations. (Before 0.8.0
    // it rejected `Array.isArray<T>(value: T): value is unknown[]`, whose
    // predicate's type is not assignable to `T`; upstream declares it as
    // TypeScript's library does since SUB-2694.)
    let runtime = RuntimeDeclarations::read().unwrap();
    assert_eq!(library_diagnostics(&runtime.packages(), &[]), []);
    // Every form of a caller's declaration renders to clean TypeScript.
    let (kitchen, base) = kitchen();
    let mut packages = runtime.packages();
    packages.push(&kitchen);
    let found = library_diagnostics(&packages, &[&base]);
    assert_eq!(found, []);
}

#[test]
fn a_prelude_whose_collections_bound_their_parameters_renders_clean_typescript() {
    // The internal file's `Array`, `Set` and iterable receivers augment the
    // bounded declarations without the bounds, which TypeScript merges
    // (`areTypeParametersIdentical`, TS2428), and its read-only views, each
    // an interface of its own, declare them (by `unknown`, which every use
    // meets).
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut prelude = runtime
        .packages()
        .into_iter()
        .find(|declaration| declaration.package_name == submilli_front_end::mangle::PRELUDE_PACKAGE)
        .unwrap()
        .clone();
    for collection in ["Array", "Set", "Map"] {
        if let Some(TypeKind::Interface { generics, .. }) = prelude
            .types
            .get_mut(collection)
            .map(|symbol| &mut symbol.kind)
        {
            for name in generics.names.clone() {
                generics.constraints.insert(name, Type::Unknown);
            }
        }
    }
    let packages: Vec<&PackageDeclaration> = runtime
        .packages()
        .into_iter()
        .map(|declaration| {
            if declaration.package_name == submilli_front_end::mangle::PRELUDE_PACKAGE {
                &prelude
            } else {
                declaration
            }
        })
        .collect();
    assert_eq!(library_diagnostics(&packages, &[]), []);
}

#[test]
fn the_internal_file_adds_only_the_members_a_prelude_lacks() {
    // SUB-2202 declares in the prelude what upstream's checker gave its
    // interfaces before: a string's, a byte array's and a match array's
    // number index and `BigInt.fromString`. The internal file writes each
    // where a prelude lacks it; a match array's base is the prelude's, of
    // `string | undefined` (row `match-array-elements`, PRF-007).
    let runtime = RuntimeDeclarations::read().unwrap();
    let internal = |packages: &[&PackageDeclaration]| {
        let scope = GlobalScope::new(packages, &[]).unwrap();
        scope.files()[super::INTERNAL_INDEX].text.clone()
    };
    let added = [
        "interface String { readonly [n: number]: string; }",
        "interface Uint8Array { [n: number]: number; }",
        "interface RegExpMatchArray { [n: number]: string; }",
        "interface RegExpExecArray { [n: number]: string; }",
        "interface BigIntConstructor { fromString(value: string): bigint; }",
    ];
    let text = internal(&runtime.packages());
    for line in added {
        assert!(!text.contains(line), "`{line}` in\n{text}");
    }
    assert!(!text.contains("RegExpMatchArray"), "{text}");
    let mut prelude = runtime
        .packages()
        .into_iter()
        .find(|declaration| declaration.package_name == submilli_front_end::mangle::PRELUDE_PACKAGE)
        .unwrap()
        .clone();
    for name in [
        "String",
        "Uint8Array",
        "RegExpMatchArray",
        "RegExpExecArray",
        "BigIntConstructor",
    ] {
        if let Some(TypeKind::Interface { index, methods, .. }) =
            prelude.types.get_mut(name).map(|symbol| &mut symbol.kind)
        {
            *index = None;
            methods.remove("fromString");
        }
    }
    let packages: Vec<&PackageDeclaration> = runtime
        .packages()
        .into_iter()
        .map(|declaration| {
            if declaration.package_name == submilli_front_end::mangle::PRELUDE_PACKAGE {
                &prelude
            } else {
                declaration
            }
        })
        .collect();
    let text = internal(&packages);
    for line in added {
        assert!(text.contains(line), "no `{line}` in\n{text}");
    }
    // Either way the files are TypeScript, and the globals file has the
    // prelude's match array bases.
    assert_eq!(
        library_diagnostics(&packages, &[]),
        library_diagnostics(&runtime.packages(), &[])
    );
    let scope = GlobalScope::new(&runtime.packages(), &[]).unwrap();
    let globals = &scope.files()[super::GLOBALS_INDEX].text;
    for name in ["RegExpMatchArray", "RegExpExecArray"] {
        let line =
            format!("interface {name} extends globalThis.__submilli_base_0<string | undefined> {{");
        assert!(globals.contains(&line), "no `{line}` in\n{globals}");
    }
    let base = "type __submilli_base_0<T> = Array<T>;";
    assert!(
        scope.files().iter().any(|file| file.text.contains(base)),
        "no `{base}`"
    );
}

#[test]
fn types_past_the_depth_limit_fail_internally() {
    // `check_declaration_types` admits 512 levels; the renderer's own bound
    // (`MAX_DEPTH`), a defence, is a limit past 1,024, and its
    // recursion at the bound fits 16 MiB, the API's documented target stack
    // (D-043; the compile thread runs on `COMPILE_STACK_BYTES`, 1 GiB, until
    // every recursion is bounded for it).
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(types_past_the_depth_limit)
        .unwrap()
        .join()
        .unwrap();
}

fn types_past_the_depth_limit() {
    let nest = |levels: usize, wrap: fn(Type) -> Type| {
        let mut ty = Type::String;
        for _ in 0..levels {
            ty = wrap(ty);
        }
        ty
    };
    let array = |ty: Type| Type::Array(Box::new(ty));
    let union = |ty: Type| Type::Union(vec![ty]);
    let mut renderer = super::render::Renderer::new();
    let ctx = super::render::Context::global(0);
    let mut out = String::new();
    let deep = nest(super::render::MAX_DEPTH + 1, array);
    assert!(matches!(
        renderer.ty(&mut out, &deep, &ctx, super::render::Position::Top, 0),
        Err(submilli_front_end::compiler_error::CompilerFailure::Limit { .. })
    ));
    let mut out = String::new();
    let shallow = nest(super::render::MAX_DEPTH - 1, array);
    assert!(
        renderer
            .ty(&mut out, &shallow, &ctx, super::render::Position::Top, 0)
            .is_ok()
    );
    assert!(super::render::is_index_key(&nest(10, union)));
    assert!(!super::render::is_index_key(&nest(
        super::render::MAX_DEPTH + 1,
        union
    )));
}

/// The global scope of the runtime's declarations and `extra`, borrowed,
/// on a thread of `stack` bytes; whether it is a limit. `extra` is dropped
/// by its owner, on the owner's stack.
fn renders_borrowed_to_a_limit(extra: &PackageDeclaration, stack: usize) -> bool {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, || {
                let runtime = RuntimeDeclarations::read().unwrap();
                let mut packages = runtime.packages();
                packages.push(extra);
                matches!(
                    GlobalScope::new(&packages, &[]),
                    Err(submilli_front_end::compiler_error::CompilerFailure::Limit { .. })
                )
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

/// The global scope of the runtime's declarations and `extra`, on a thread
/// of `stack` bytes; whether it is a limit.
fn renders_to_a_limit(extra: PackageDeclaration, stack: usize) -> bool {
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let runtime = RuntimeDeclarations::read().unwrap();
            let mut packages = runtime.packages();
            packages.push(&extra);
            let limited = matches!(
                GlobalScope::new(&packages, &[]),
                Err(submilli_front_end::compiler_error::CompilerFailure::Limit { .. })
            );
            drop(packages);
            drop(runtime);
            // A deep declaration is dropped level by level by its own
            // recursion; its depth here is the test's, not the renderer's.
            drop(extra);
            limited
        })
        .unwrap()
        .join()
        .unwrap()
}

fn package_alias(name: &str, ty: Type) -> submilli_front_end::TypeSymbol {
    submilli_front_end::TypeSymbol {
        name: name.to_string(),
        mangled_name: submilli_front_end::mangle::package_symbol("@acme/deep", name),
        declaration_span: submilli_front_end::Span::at(submilli_front_end::FileId(0)),
        kind: TypeKind::Alias {
            generics: GenericParameters::default(),
            ty,
            doc: None,
        },
        type_only: false,
    }
}

#[test]
fn a_template_over_a_long_alias_chain_is_a_limit() {
    // `` `${A0}` `` of `A0 = A1 = ... = A99999 = string`: judging the
    // substitution follows the chain alias by alias, each a level of the
    // depth bound, on the API's documented 16 MiB stack.
    let mut deep = PackageDeclaration::with_package("@acme/deep");
    let link = |index: usize| Type::AliasRef {
        mangled: submilli_front_end::mangle::package_symbol("@acme/deep", &format!("A{index}")),
        package: Package("@acme/deep".to_string()),
        name: format!("A{index}"),
        args: Vec::new(),
    };
    for index in 0..100_000 {
        let name = format!("A{index}");
        let body = if index == 99_999 {
            Type::String
        } else {
            link(index + 1)
        };
        deep.types.insert(name.clone(), package_alias(&name, body));
    }
    deep.types.insert(
        "T".to_string(),
        package_alias(
            "T",
            Type::TemplateLiteral {
                parts: vec![String::new(), String::new()],
                substitutions: vec![link(0)],
            },
        ),
    );
    assert!(renders_to_a_limit(deep, 16 << 20));
}

#[test]
fn twin_declarations_of_a_deep_key_are_told_apart_by_identity() {
    // Two keys that are no identifiers, each a copy of one interface whose
    // index key nests 300,000 levels (no limit measures an index key):
    // comparing their contents would recurse past any stack.
    let deep_key = || {
        let mut key = Type::String;
        for _ in 0..300_000 {
            key = Type::Union(vec![key]);
        }
        key
    };
    let interface = |key: Type| submilli_front_end::TypeSymbol {
        name: "I".to_string(),
        mangled_name: submilli_front_end::mangle::package_symbol("@acme/deep", "I"),
        declaration_span: submilli_front_end::Span::at(submilli_front_end::FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: BTreeMap::new(),
            properties: BTreeMap::new(),
            index: Some(IndexSignature {
                string_keyof_includes_number: true,
                key: Box::new(key),
                value: Box::new(Type::Number),
                readonly: false,
            }),
            dispatch: submilli_front_end::Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    };
    let limited = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let mut deep = PackageDeclaration::with_package("@acme/deep");
            deep.types.insert("a-b".to_string(), interface(deep_key()));
            deep.types.insert("c-d".to_string(), interface(deep_key()));
            // The renderer on 64 MiB; the declaration's drop, level by
            // level by its own recursion, on this thread's 256 MiB.
            let limited = renders_borrowed_to_a_limit(&deep, 64 << 20);
            drop(deep);
            limited
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(limited);
}

/// `levels` function types, each the bound of the next one's own type
/// parameter: `<T extends <T extends … () => void>() => void>() => void`.
fn bound_chain(levels: usize) -> Type {
    let mut ty = Type::String;
    for _ in 0..levels {
        ty = Type::Function {
            generics: GenericParameters {
                names: vec!["T".to_string()],
                constraints: Box::new(BTreeMap::from([("T".to_string(), ty)])),
                defaults: Box::default(),
            },
            params: Vec::new(),
            optional: 0,
            ret: Box::new(Type::Void),
            predicate: None,
            has_rest: false,
        };
    }
    ty
}

#[test]
fn a_generic_function_types_bounds_count_toward_the_renderers_depth() {
    // A bound of a generic function type's own type parameter is written at
    // the type's depth (INT-029, round 1), so a chain through bounds meets
    // `MAX_DEPTH` as any nesting does.
    let mut renderer = super::render::Renderer::new();
    let ctx = super::render::Context::global(0);
    let mut out = String::new();
    assert!(matches!(
        renderer.ty(
            &mut out,
            &bound_chain(super::render::MAX_DEPTH + 1),
            &ctx,
            super::render::Position::Top,
            0
        ),
        Err(submilli_front_end::compiler_error::CompilerFailure::Limit { .. })
    ));
    let mut out = String::new();
    assert!(
        renderer
            .ty(
                &mut out,
                &bound_chain(super::render::MAX_DEPTH - 1),
                &ctx,
                super::render::Position::Top,
                0
            )
            .is_ok()
    );
}

#[test]
fn a_deep_index_key_of_generic_function_types_is_a_limit_on_the_documented_stack() {
    // No limit of the declaration measures an index key: the renderer's
    // depth stops a key that nests 300,000 generic function types through
    // their bounds, on 16 MiB (the API's documented target stack, D-043).
    let limited = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let mut deep = PackageDeclaration::with_package("@acme/deep");
            deep.types.insert(
                "I".to_string(),
                submilli_front_end::TypeSymbol {
                    name: "I".to_string(),
                    mangled_name: submilli_front_end::mangle::package_symbol("@acme/deep", "I"),
                    declaration_span: submilli_front_end::Span::at(submilli_front_end::FileId(0)),
                    kind: TypeKind::Interface {
                        call: None,
                        construct: None,
                        extends: Vec::new(),
                        more_indexes: Vec::new(),
                        generics: GenericParameters::default(),
                        methods: BTreeMap::new(),
                        properties: BTreeMap::new(),
                        index: Some(IndexSignature {
                            string_keyof_includes_number: true,
                            key: Box::new(bound_chain(300_000)),
                            value: Box::new(Type::Number),
                            readonly: false,
                        }),
                        dispatch: submilli_front_end::Dispatch::VTable,
                        doc: None,
                    },
                    type_only: false,
                },
            );
            // The renderer on 16 MiB; the declaration's drop, level by
            // level by its own recursion, on this thread's 256 MiB.
            let limited = renders_borrowed_to_a_limit(&deep, 16 << 20);
            drop(deep);
            limited
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(limited);
}

// ---------------------------------------------------------------------
// INT-017: the contract's forms at `b13b1727`
// ---------------------------------------------------------------------

/// `@acme/forms`: a declaration of each form the contract holds since the
/// re-pin of INT-017 (D-221): an interface's bases (CD-005), of this
/// package and of another, generic and not; a method of two signatures
/// (`MethodSig::overloads`); assertion predicates (CD-012); an object type
/// of a `string` and a `number` index signature (CD-013); and mapped,
/// conditional and intersection types that stay generic (CD-004).
fn forms() -> (PackageDeclaration, PackageDeclaration) {
    use submilli_front_end::types::MappedModifier;
    use submilli_front_end::{
        Dispatch, FileId, MethodOverload, PredicateKind, Span, TypeSymbol, ValueSymbol,
    };
    const FORMS: &str = "@acme/forms";
    const BASES: &str = "@acme/bases";
    let mangled =
        |package: &str, name: &str| submilli_front_end::mangle::package_symbol(package, name);
    let var = |name: &str| Type::TypeVar(name.to_string());
    let generics = |names: &[&str]| GenericParameters {
        names: names.iter().map(|name| (*name).to_string()).collect(),
        constraints: Box::default(),
        defaults: Box::default(),
    };
    let property = |ty: Type| PropertySig {
        ty,
        readonly: false,
        optional: false,
        intrinsic: false,
        doc: None,
    };
    let method = |params: Vec<Param>, ret: Type, predicate: Option<TypePredicate>| MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params,
        ret,
        predicate,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let interface = |package: &str,
                     name: &str,
                     generics: GenericParameters,
                     extends: Vec<Type>,
                     properties: Vec<(&str, Type)>,
                     methods: Vec<(&str, MethodSig)>| TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends,
            generics,
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            properties: properties
                .into_iter()
                .map(|(name, ty)| (name.to_string(), property(ty)))
                .collect(),
            index: None,
            more_indexes: Vec::new(),
            dispatch: Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    };
    let reference = |package: &str, name: &str, args: Vec<Type>| {
        Type::interface_ref(
            Package(package.to_string()),
            name,
            mangled(package, name),
            args,
        )
    };
    let function =
        |name: &str, generics: GenericParameters, params: Vec<Param>, ret: Type| ValueSymbol {
            name: name.to_string(),
            mangled_name: mangled(FORMS, name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics,
                params,
                ret,
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        };
    let mut bases = PackageDeclaration::with_package(BASES);
    bases.types.insert(
        "Named".to_string(),
        interface(
            BASES,
            "Named",
            GenericParameters::default(),
            Vec::new(),
            vec![("name", Type::String)],
            Vec::new(),
        ),
    );
    let mut forms = PackageDeclaration::with_package(FORMS);
    let mut overloaded = method(vec![Param::new("x", Type::Number)], Type::Number, None);
    overloaded.overloads.push(MethodOverload {
        generics: GenericParameters::default(),
        params: vec![Param::new("x", Type::String)],
        ret: Type::String,
        predicate: None,
    });
    let asserts = method(
        vec![Param::new("x", Type::Unknown)],
        Type::Void,
        Some(TypePredicate {
            parameter_index: 0,
            asserted_type: Type::String,
            kind: PredicateKind::Asserts,
            subject: submilli_front_end::PredicateSubject::Parameter,
        }),
    );
    let truthy = method(
        vec![Param::new("x", Type::Unknown)],
        Type::Void,
        Some(TypePredicate {
            parameter_index: 0,
            asserted_type: Type::Unknown,
            kind: PredicateKind::AssertsTruthy,
            subject: submilli_front_end::PredicateSubject::Parameter,
        }),
    );
    forms.types.extend([
        (
            "Box".to_string(),
            interface(
                FORMS,
                "Box",
                generics(&["T"]),
                Vec::new(),
                vec![("value", var("T"))],
                Vec::new(),
            ),
        ),
        (
            "Labelled".to_string(),
            interface(
                FORMS,
                "Labelled",
                generics(&["U"]),
                vec![
                    reference(FORMS, "Box", vec![Type::Array(Box::new(var("U")))]),
                    reference(BASES, "Named", Vec::new()),
                ],
                vec![
                    ("value", Type::Array(Box::new(var("U")))),
                    ("name", Type::String),
                    ("label", Type::String),
                ],
                vec![("pick", overloaded), ("check", asserts), ("ok", truthy)],
            ),
        ),
    ]);
    let signature = |key: Type, value: Type| IndexSignature {
        string_keyof_includes_number: true,
        key: Box::new(key),
        value: Box::new(value),
        readonly: false,
    };
    let table = Type::Object {
        fields: BTreeMap::new(),
        index: Some(signature(
            Type::String,
            Type::union(vec![Type::Number, Type::String]),
        )),
        more_indexes: vec![signature(Type::Number, Type::Number)],
    };
    let mapped = Type::Mapped {
        key: "K".to_string(),
        constraint: Box::new(Type::KeyOf(Box::new(var("T")))),
        name: None,
        template: Box::new(Type::indexed_access(var("T"), var("K"))),
        optional: MappedModifier::Add,
        readonly: MappedModifier::Keep,
    };
    let conditional = Type::Conditional {
        infer_constraints: Vec::new(),
        check: Box::new(var("T")),
        extends: Box::new(Type::Array(Box::new(var("U")))),
        infers: vec!["U".to_string()],
        true_ty: Box::new(var("U")),
        false_ty: Box::new(Type::Never),
    };
    let branded = Type::intersection(vec![
        Type::String,
        Type::Object {
            fields: BTreeMap::from([(
                "brand".to_string(),
                ObjectField {
                    ty: Type::StringLiteral("id".to_string()),
                    optional: false,
                    readonly: true,
                    method: false,
                },
            )]),
            index: None,
            more_indexes: Vec::new(),
        },
    ]);
    forms.values.extend([
        (
            "count".to_string(),
            function(
                "count",
                GenericParameters::default(),
                vec![Param::new("t", table)],
                Type::Number,
            ),
        ),
        (
            "patch".to_string(),
            function(
                "patch",
                generics(&["T"]),
                vec![Param::new("base", var("T")), Param::new("change", mapped)],
                var("T"),
            ),
        ),
        (
            "element".to_string(),
            function(
                "element",
                generics(&["T"]),
                vec![Param::new("xs", var("T"))],
                conditional,
            ),
        ),
        (
            "brand".to_string(),
            function(
                "brand",
                GenericParameters::default(),
                vec![Param::new("s", Type::String)],
                branded,
            ),
        ),
        (
            "both".to_string(),
            function(
                "both",
                generics(&["T", "U"]),
                vec![Param::new(
                    "x",
                    Type::intersection(vec![var("T"), var("U")]),
                )],
                Type::intersection(vec![var("T"), var("U")]),
            ),
        ),
    ]);
    // An interface of a `string` and a `number` signature, whose base
    // names a declaration at another arity (no clause).
    let mut table = interface(
        FORMS,
        "Table",
        GenericParameters::default(),
        vec![reference(FORMS, "Box", Vec::new())],
        Vec::new(),
        Vec::new(),
    );
    if let TypeKind::Interface {
        index,
        more_indexes,
        ..
    } = &mut table.kind
    {
        *index = Some(signature(Type::String, Type::Unknown));
        *more_indexes = vec![signature(Type::Number, Type::Number)];
    }
    forms.types.insert("Table".to_string(), table);
    // A base whose declaration bounds its type parameter.
    let mut bounded_generics = generics(&["T"]);
    bounded_generics
        .constraints
        .insert("T".to_string(), Type::String);
    forms.types.extend([
        (
            "Bounded".to_string(),
            interface(
                FORMS,
                "Bounded",
                bounded_generics,
                Vec::new(),
                vec![("value", var("T"))],
                Vec::new(),
            ),
        ),
        (
            "Sub".to_string(),
            interface(
                FORMS,
                "Sub",
                GenericParameters::default(),
                vec![reference(
                    FORMS,
                    "Bounded",
                    vec![Type::StringLiteral("a".to_string())],
                )],
                vec![("value", Type::StringLiteral("a".to_string()))],
                Vec::new(),
            ),
        ),
    ]);
    // An `infer` name inside a conditional type inside an `extends`
    // clause; a conditional type as an array's element; a union as an
    // intersection's member.
    let inner = Type::Conditional {
        infer_constraints: Vec::new(),
        check: Box::new(var("T")),
        extends: Box::new(Type::String),
        infers: Vec::new(),
        true_ty: Box::new(var("A")),
        false_ty: Box::new(Type::Never),
    };
    let nested = Type::Conditional {
        infer_constraints: Vec::new(),
        check: Box::new(var("T")),
        extends: Box::new(Type::Array(Box::new(inner))),
        infers: vec!["A".to_string()],
        true_ty: Box::new(var("A")),
        false_ty: Box::new(Type::Never),
    };
    let simple = Type::Conditional {
        infer_constraints: Vec::new(),
        check: Box::new(var("T")),
        extends: Box::new(Type::String),
        infers: Vec::new(),
        true_ty: Box::new(Type::NumberLiteral(LiteralF64(1.0))),
        false_ty: Box::new(Type::NumberLiteral(LiteralF64(2.0))),
    };
    forms.values.extend([
        (
            "nested".to_string(),
            function(
                "nested",
                generics(&["T"]),
                vec![Param::new("x", var("T"))],
                nested,
            ),
        ),
        (
            "wrapped".to_string(),
            function(
                "wrapped",
                generics(&["T"]),
                vec![Param::new("x", Type::Array(Box::new(simple)))],
                Type::intersection(vec![
                    Type::union(vec![Type::Number, Type::String]),
                    var("T"),
                ]),
            ),
        ),
    ]);
    (forms, bases)
}

#[test]
fn the_forms_of_the_new_pin_render_as_typescript_writes_them() {
    let runtime = RuntimeDeclarations::read().unwrap();
    let (forms, bases) = forms();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.extend([&forms, &bases]);
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let text: String = scope
        .files()
        .iter()
        .map(|file| file.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        // Each base by a global alias of a reserved name, which an
        // `extends` clause takes (an `import()` type it does not).
        "interface Labelled<U> extends globalThis.__submilli_base_1<U[]>, globalThis.__submilli_base_2 {",
        "type __submilli_base_1<T> = import(\"@acme/forms\").Box<T>;",
        "type __submilli_base_2 = import(\"@acme/bases\").Named;",
        "= import(\"@acme/forms\").Bounded<T>;",
        "<T extends string> = import(\"@acme/forms\").Bounded<T>;",
        // A method's overloads, in their order.
        "pick(x: number): number;\npick(x: string): string;",
        // Assertion signatures.
        "check(x: unknown): asserts x is string;",
        "ok(x: unknown): asserts x;",
        // Every index signature.
        "[key: string]: number | string; [key: number]: number;",
        // The type operators that stay generic.
        "change: { [K in keyof T]?: T[K]; }",
        "T extends (infer U)[] ? U : never",
        "string & { readonly brand: \"id\"; }",
        "x: T & U): T & U",
        "interface Table {",
        "[key: string]: unknown;\n[key: number]: number;",
        "T extends (T extends string ? infer A : never)[] ? A : never",
        "x: (T extends string ? 1 : 2)[]): (number | string) & T",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
}

#[test]
fn the_forms_of_the_new_pin_render_clean_typescript() {
    // The rendered files, checked as TypeScript checks a library, report
    // nothing the runtime's own declarations do not.
    let runtime = RuntimeDeclarations::read().unwrap();
    let (forms, bases) = forms();
    let base = library_diagnostics(&runtime.packages(), &[]);
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.extend([&forms, &bases]);
    assert_eq!(library_diagnostics(&packages, &[]), base);
}

#[test]
fn an_alias_body_of_the_new_forms_is_the_same_only_where_it_is() {
    // `aliases::same` of the forms of the new pin: an object's every
    // signature, a predicate's kind, a mapped type's key that a binding
    // would capture, and intersections.
    use submilli_front_end::PredicateKind;
    use submilli_front_end::types::MappedModifier;
    let steps = std::cell::Cell::new(0);
    let none = BTreeMap::new();
    let same = |a: &Type, b: &Type, bindings: &BTreeMap<&str, &Type>| {
        super::aliases::same(a, b, bindings, &steps, 0).unwrap()
    };
    let signature = |key: Type| IndexSignature {
        string_keyof_includes_number: true,
        key: Box::new(key),
        value: Box::new(Type::Number),
        readonly: false,
    };
    let object = |more: Vec<IndexSignature>| Type::Object {
        fields: BTreeMap::new(),
        index: Some(signature(Type::String)),
        more_indexes: more,
    };
    assert!(same(
        &object(vec![signature(Type::Number)]),
        &object(vec![signature(Type::Number)]),
        &none
    ));
    assert!(!same(
        &object(vec![signature(Type::Number)]),
        &object(Vec::new()),
        &none
    ));
    let guard = |kind: PredicateKind| Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Unknown],
        optional: 0,
        ret: Box::new(Type::Void),
        predicate: Some(Box::new(TypePredicate {
            parameter_index: 0,
            asserted_type: Type::String,
            kind,
            subject: submilli_front_end::PredicateSubject::Parameter,
        })),
        has_rest: false,
    };
    assert!(same(
        &guard(PredicateKind::Asserts),
        &guard(PredicateKind::Asserts),
        &none
    ));
    assert!(!same(
        &guard(PredicateKind::Asserts),
        &guard(PredicateKind::Guard),
        &none
    ));
    // A predicate's subject (CD-037): a `This` predicate is no
    // parameter's, and its index, which names nothing, is not compared.
    let subject = |subject: submilli_front_end::PredicateSubject, index: u32| Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Unknown],
        optional: 0,
        ret: Box::new(Type::Boolean),
        predicate: Some(Box::new(TypePredicate {
            parameter_index: index,
            asserted_type: Type::String,
            kind: PredicateKind::Guard,
            subject,
        })),
        has_rest: false,
    };
    let (this, parameter) = (
        submilli_front_end::PredicateSubject::This,
        submilli_front_end::PredicateSubject::Parameter,
    );
    assert!(same(&subject(this, 0), &subject(this, 0), &none));
    assert!(same(&subject(this, 0), &subject(this, 1), &none));
    assert!(!same(&subject(this, 0), &subject(parameter, 0), &none));
    assert!(!same(&subject(parameter, 0), &subject(parameter, 1), &none));
    let mapped = Type::Mapped {
        key: "K".to_string(),
        constraint: Box::new(Type::KeyOf(Box::new(Type::TypeVar("T".to_string())))),
        name: None,
        template: Box::new(Type::TypeVar("K".to_string())),
        optional: MappedModifier::Keep,
        readonly: MappedModifier::Keep,
    };
    assert!(same(&mapped, &mapped, &none));
    let number = Type::Number;
    let capturing = BTreeMap::from([("K", &number)]);
    assert!(!same(&mapped, &mapped, &capturing));
    // The key is the mapped type's own, not the binding of that name: a
    // carried template of the binding's type is no match.
    let of_number = Type::Mapped {
        key: "K".to_string(),
        constraint: Box::new(Type::KeyOf(Box::new(Type::TypeVar("T".to_string())))),
        name: None,
        template: Box::new(Type::Number),
        optional: MappedModifier::Keep,
        readonly: MappedModifier::Keep,
    };
    assert!(!same(&mapped, &of_number, &capturing));
    let both = Type::intersection(vec![Type::TypeVar("T".to_string()), Type::String]);
    assert!(same(&both, &both, &none));
    assert!(!same(
        &both,
        &Type::intersection(vec![Type::TypeVar("T".to_string()), Type::Number]),
        &none
    ));
}

#[test]
fn an_alias_body_of_a_variadic_tuple_or_a_constrained_infer_is_the_same_only_where_it_is() {
    // `aliases::same` of the forms of `465e9495` (INT-091): a tuple's
    // variadic element (its position and type) and a conditional type's
    // `infer` constraints (by position, CD-031).
    use submilli_front_end::types::{TupleType, Variadic};
    let steps = std::cell::Cell::new(0);
    let none = BTreeMap::new();
    let same = |a: &Type, b: &Type| super::aliases::same(a, b, &none, &steps, 0).unwrap();
    let tuple = |variadic: Option<(usize, &str)>| {
        Type::Tuple(TupleType {
            elements: vec![Type::String],
            optional: 0,
            variadic: variadic.map(|(at, name)| Variadic {
                at,
                ty: Box::new(Type::TypeVar(name.to_string())),
            }),
        })
    };
    assert!(same(&tuple(Some((1, "T"))), &tuple(Some((1, "T")))));
    assert!(same(&tuple(None), &tuple(None)));
    assert!(!same(&tuple(Some((1, "T"))), &tuple(Some((0, "T")))));
    assert!(!same(&tuple(Some((1, "T"))), &tuple(Some((1, "U")))));
    assert!(!same(&tuple(Some((1, "T"))), &tuple(None)));
    assert!(!same(&tuple(None), &tuple(Some((1, "T")))));
    let conditional = |infer_constraints: Vec<Option<Type>>| Type::Conditional {
        check: Box::new(Type::TypeVar("T".to_string())),
        extends: Box::new(Type::Array(Box::new(Type::TypeVar("N".to_string())))),
        infers: vec!["N".to_string()],
        infer_constraints,
        true_ty: Box::new(Type::TypeVar("N".to_string())),
        false_ty: Box::new(Type::Never),
    };
    assert!(same(
        &conditional(vec![Some(Type::String)]),
        &conditional(vec![Some(Type::String)])
    ));
    assert!(same(&conditional(vec![None]), &conditional(vec![None])));
    assert!(same(&conditional(Vec::new()), &conditional(Vec::new())));
    for (declared, carried) in [
        (vec![Some(Type::String)], vec![Some(Type::Number)]),
        (vec![Some(Type::String)], vec![None]),
        (vec![None], vec![Some(Type::String)]),
        (vec![Some(Type::String)], Vec::new()),
    ] {
        assert!(
            !same(
                &conditional(declared.clone()),
                &conditional(carried.clone())
            ),
            "{declared:?} {carried:?}"
        );
    }
}

/// `@acme/signatures`, of the forms of `3f7ba121` (INT-029): an interface
/// `Fn` with a call signature and its overload, a construct signature, and
/// methods named `"@call"` and `"new"` (SUB-1524); a function `twice` of a
/// generic function type's parameter, its type parameters bounded and not
/// (SUB-2137); and an alias of a generic function type.
fn signature_forms() -> PackageDeclaration {
    use submilli_front_end::{Dispatch, FileId, MethodOverload, Span, TypeSymbol, ValueSymbol};
    const SIGNATURES: &str = "@acme/signatures";
    let mangled = |name: &str| submilli_front_end::mangle::package_symbol(SIGNATURES, name);
    let var = |name: &str| Type::TypeVar(name.to_string());
    let method = |params: Vec<Param>, ret: Type| MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params,
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let fn_ref = Type::interface_ref(
        Package(SIGNATURES.to_string()),
        "Fn",
        mangled("Fn"),
        Vec::new(),
    );
    let mut call = method(vec![Param::new("n", Type::Number)], Type::String);
    call.overloads.push(MethodOverload {
        generics: GenericParameters::default(),
        params: vec![Param::new("n", Type::String)],
        ret: Type::Number,
        predicate: None,
    });
    let mut declaration = PackageDeclaration::with_package(SIGNATURES);
    declaration.types.insert(
        "Fn".to_string(),
        TypeSymbol {
            name: "Fn".to_string(),
            mangled_name: mangled("Fn"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Interface {
                extends: Vec::new(),
                generics: GenericParameters::default(),
                methods: BTreeMap::from([
                    ("@call".to_string(), method(Vec::new(), Type::Number)),
                    ("new".to_string(), method(Vec::new(), Type::Boolean)),
                ]),
                call: Some(call),
                construct: Some(method(vec![Param::new("s", Type::String)], fn_ref)),
                properties: BTreeMap::new(),
                index: None,
                more_indexes: Vec::new(),
                dispatch: Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    );
    let generic = |generics: GenericParameters| Type::Function {
        generics,
        params: vec![var("T"), var("U")],
        optional: 0,
        ret: Box::new(var("T")),
        predicate: None,
        has_rest: false,
    };
    let bounded = GenericParameters {
        names: vec!["T".to_string(), "U".to_string()],
        constraints: Box::new(BTreeMap::from([("T".to_string(), Type::String)])),
        defaults: Box::default(),
    };
    declaration.values.insert(
        "twice".to_string(),
        ValueSymbol {
            name: "twice".to_string(),
            mangled_name: mangled("twice"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params: vec![Param::new("f", generic(bounded))],
                ret: Type::Number,
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    );
    declaration.types.insert(
        "Pair".to_string(),
        TypeSymbol {
            name: "Pair".to_string(),
            mangled_name: mangled("Pair"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: generic(GenericParameters::unconstrained(vec![
                    "T".to_string(),
                    "U".to_string(),
                ])),
                doc: None,
            },
            type_only: false,
        },
    );
    declaration
}

#[test]
fn the_forms_of_the_repin_render_as_typescript_writes_them() {
    // INT-029: the signatures apart from the methods, each method as any
    // other of its name, and a generic function type with its own type
    // parameters in scope.
    let runtime = RuntimeDeclarations::read().unwrap();
    let forms = signature_forms();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&forms);
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let text: String = scope
        .files()
        .iter()
        .map(|file| file.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "export interface Fn {\n\"@call\"(): number;\n\"new\"(): boolean;\n(n: number): string;\n(n: string): number;\nnew (s: string): Fn;\n}",
        "export type Pair = <T, U>(arg0: T, arg1: U) => T;",
        "export function twice(f: <T extends string, U>(arg0: T, arg1: U) => T): number;",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
}

#[test]
fn the_forms_of_the_repin_render_clean_typescript() {
    let runtime = RuntimeDeclarations::read().unwrap();
    let forms = signature_forms();
    let base = library_diagnostics(&runtime.packages(), &[]);
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&forms);
    assert_eq!(library_diagnostics(&packages, &[]), base);
}

#[test]
fn the_forms_of_the_repin_round_trip_through_the_checker() {
    // The checker's reading of each rendered form is the declaration's:
    // the call and construct signatures with their overloads, the methods
    // of their names, and the generic function types.
    let runtime = RuntimeDeclarations::read().unwrap();
    let forms = signature_forms();
    let mut packages = runtime.packages();
    packages.push(&forms);
    let (count, problems) = round_trip(&packages);
    // The module, `Fn`, `Pair` and `twice`.
    assert_eq!(count, RUNTIME_ENTRIES + 4, "entries");
    assert!(
        problems.is_empty(),
        "{} of {count} entries differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn a_generic_function_types_alias_body_is_the_same_only_where_it_is() {
    // `aliases::same` of generic function types (SUB-2137): the same
    // names and bounds; a binding of a bound name's name is no match.
    let steps = std::cell::Cell::new(0);
    let none = BTreeMap::new();
    let same = |a: &Type, b: &Type, bindings: &BTreeMap<&str, &Type>| {
        super::aliases::same(a, b, bindings, &steps, 0).unwrap()
    };
    let var = |name: &str| Type::TypeVar(name.to_string());
    let function = |names: &[&str], bound: Option<Type>| Type::Function {
        generics: GenericParameters {
            names: names.iter().map(|name| (*name).to_string()).collect(),
            constraints: Box::new(
                bound
                    .map(|bound| BTreeMap::from([("T".to_string(), bound)]))
                    .unwrap_or_default(),
            ),
            defaults: Box::default(),
        },
        params: vec![var("T")],
        optional: 0,
        ret: Box::new(var("T")),
        predicate: None,
        has_rest: false,
    };
    let plain = function(&["T"], None);
    assert!(same(&plain, &plain, &none));
    assert!(!same(&plain, &function(&[], None), &none));
    assert!(!same(&plain, &function(&["T", "U"], None), &none));
    let bounded = function(&["T"], Some(Type::String));
    assert!(same(&bounded, &bounded, &none));
    assert!(!same(&bounded, &plain, &none));
    assert!(!same(
        &bounded,
        &function(&["T"], Some(Type::Number)),
        &none
    ));
    let number = Type::Number;
    let capturing = BTreeMap::from([("T", &number)]);
    assert!(!same(&plain, &plain, &capturing));
    // The type parameter is the function type's own, not the binding of
    // that name: a carried body of the binding's type is no match.
    let of_number = Type::Function {
        generics: GenericParameters::unconstrained(vec!["T".to_string()]),
        params: vec![Type::Number],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    };
    assert!(!same(&plain, &of_number, &capturing));
    // The bounds compare with the bindings of the declaration.
    let outer = function(&["T"], Some(var("A")));
    let bound_to = BTreeMap::from([("A", &number)]);
    assert!(same(
        &outer,
        &function(&["T"], Some(Type::Number)),
        &bound_to
    ));
    // The defaults too (CD-036): a default is part of the type.
    let defaulted = |default: Option<Type>| Type::Function {
        generics: GenericParameters {
            names: vec!["T".to_string()],
            constraints: Box::default(),
            defaults: Box::new(
                default
                    .map(|default| BTreeMap::from([("T".to_string(), default)]))
                    .unwrap_or_default(),
            ),
        },
        params: Vec::new(),
        optional: 0,
        ret: Box::new(var("T")),
        predicate: None,
        has_rest: false,
    };
    let of_string = defaulted(Some(Type::String));
    assert!(same(&of_string, &of_string, &none));
    assert!(!same(&of_string, &defaulted(Some(Type::Number)), &none));
    assert!(!same(&of_string, &defaulted(None), &none));
    assert!(same(
        &defaulted(Some(var("A"))),
        &defaulted(Some(Type::Number)),
        &bound_to
    ));
}

#[test]
fn many_infer_names_are_looked_up_in_linear_time() {
    // A caller's conditional type of 200,000 `infer` names whose `extends`
    // names a type variable 30,000 times: each is looked up once in the
    // open names (a map), not in each list of them.
    let runtime = RuntimeDeclarations::read().unwrap();
    let (mut forms, bases) = forms();
    let infers: Vec<String> = (0..200_000).map(|index| format!("I{index}")).collect();
    let conditional = Type::Conditional {
        infer_constraints: Vec::new(),
        check: Box::new(Type::TypeVar("T".to_string())),
        extends: Box::new(Type::Tuple(TupleType {
            variadic: None,
            elements: vec![Type::TypeVar("T".to_string()); 30_000],
            optional: 0,
        })),
        infers,
        true_ty: Box::new(Type::Number),
        false_ty: Box::new(Type::Never),
    };
    if let Some(submilli_front_end::ValueSymbol {
        kind: ValueKind::Function { ret, .. },
        ..
    }) = forms.values.get_mut("patch")
    {
        *ret = conditional;
    }
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.extend([&forms, &bases]);
    let started = std::time::Instant::now();
    let scope = GlobalScope::new(&packages, &[]);
    assert!(scope.is_ok());
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

/// The tuple of `elements`, each required.
fn required_tuple(elements: Vec<Type>) -> Type {
    Type::Tuple(TupleType {
        elements,
        optional: 0,
        variadic: None,
    })
}

/// A caller's package `@acme/infers` of aliases of one type parameter `T`,
/// each `T extends <extends> ? <true> : never` of the `infer` names given
/// with their constraints (INT-079).
fn infer_forms(forms: Vec<(&str, Type, Vec<(&str, Option<Type>)>, Type)>) -> PackageDeclaration {
    use submilli_front_end::{FileId, Span, TypeSymbol};
    const INFERS: &str = "@acme/infers";
    let mut package = PackageDeclaration::with_package(INFERS);
    for (name, extends, infers, true_ty) in forms {
        let conditional = Type::Conditional {
            check: Box::new(Type::TypeVar("T".to_string())),
            extends: Box::new(extends),
            infers: infers.iter().map(|(name, _)| (*name).to_string()).collect(),
            infer_constraints: infers.into_iter().map(|(_, bound)| bound).collect(),
            true_ty: Box::new(true_ty),
            false_ty: Box::new(Type::Never),
        };
        package.types.insert(
            name.to_string(),
            TypeSymbol {
                name: name.to_string(),
                mangled_name: submilli_front_end::mangle::package_symbol(INFERS, name),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::Alias {
                    generics: GenericParameters {
                        names: vec!["T".to_string()],
                        constraints: Box::default(),
                        defaults: Box::default(),
                    },
                    ty: conditional,
                    doc: None,
                },
                type_only: false,
            },
        );
    }
    package
}

#[test]
fn an_infer_name_renders_with_its_constraint() {
    let var = |name: &str| Type::TypeVar(name.to_string());
    let tuple = required_tuple;
    let array = |element: Type| Type::Array(Box::new(element));
    let or_null = |ty: Type| Type::union(vec![ty, Type::Null]);
    let forms = infer_forms(vec![
        // An array's element is wrapped, as is a union's member, whose
        // constraint would take the rest of the union.
        (
            "First",
            array(var("N")),
            vec![("N", Some(Type::String))],
            var("N"),
        ),
        (
            "Some",
            tuple(vec![or_null(var("N"))]),
            vec![("N", Some(Type::String))],
            var("N"),
        ),
        // A constraint that is a conditional type is wrapped, and may name
        // the type parameters in scope and the name itself.
        (
            "Nested",
            tuple(vec![var("N")]),
            vec![(
                "N",
                Some(Type::Conditional {
                    check: Box::new(var("T")),
                    extends: Box::new(var("M")),
                    infers: vec!["M".to_string()],
                    infer_constraints: Vec::new(),
                    true_ty: Box::new(array(or_null(var("N")))),
                    false_ty: Box::new(Type::Never),
                }),
            )],
            var("N"),
        ),
        // A name written twice states it once.
        (
            "Twice",
            tuple(vec![var("N"), var("N")]),
            vec![("N", Some(Type::String))],
            var("N"),
        ),
        // A template's substitution, constrained or not.
        (
            "Digits",
            Type::TemplateLiteral {
                parts: vec!["v".to_string(), ".".to_string(), String::new()],
                substitutions: vec![var("N"), var("M")],
            },
            vec![("N", Some(Type::Number)), ("M", None)],
            tuple(vec![var("N"), var("M")]),
        ),
        // A constraint that names another name of the clause, and a type
        // parameter in scope: by an alias that implies it.
        (
            "Within",
            tuple(vec![var("A"), var("B")]),
            vec![
                ("A", None),
                ("B", Some(Type::union(vec![var("A"), var("T")]))),
            ],
            var("B"),
        ),
        // Names the `extends` type holds no use of.
        (
            "Forgotten",
            Type::String,
            vec![("N", Some(Type::Number)), ("M", Some(Type::Unknown))],
            tuple(vec![var("N"), var("M")]),
        ),
        (
            "ForgottenInTuple",
            tuple(vec![var("A"), Type::Number]),
            vec![("A", None), ("N", Some(Type::Unknown))],
            tuple(vec![var("A"), var("N")]),
        ),
    ]);
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&forms);
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let text: String = scope
        .files()
        .iter()
        .map(|file| file.text.as_str())
        .collect();
    for expected in [
        "T extends (infer N extends string)[] ? N : never",
        "T extends [null | (infer N extends string)] ? N : never",
        "T extends [infer N extends (T extends infer M ? (null | N)[] : never)] ? N : never",
        "T extends [infer N extends string, infer N] ? N : never",
        "T extends `v${infer N extends number}.${infer M}` ? [N, M] : never",
        "T extends [infer A, globalThis.__submilli_infer_0<infer A, T, infer B>] ? B : never",
        "type __submilli_infer_0<A, T, B extends A | T> = B;",
        "T extends globalThis.__submilli_infer<string, [infer N extends number, infer M extends unknown]> ? [N, M] : never",
        "T extends [globalThis.__submilli_infer<infer A, [infer N extends unknown]>, number] ? [A, N] : never",
        "type __submilli_infer<T, U> = T;",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
    // Clean TypeScript, of the types TypeScript gives the same
    // conditional types written out (`Within` by `Sub<infer A, infer B>`,
    // `Forgotten` by an alias that forgets its argument).
    assert_eq!(
        library_diagnostics(&packages, &[]),
        library_diagnostics(&runtime.packages(), &[])
    );
    let messages = |uses: &str| {
        let script = format!(
            "import type {{ First, Some, Twice, Digits, Within, Forgotten, ForgottenInTuple }} from \"@acme/infers\";\nexport {{}};\n{uses}\n"
        );
        program_diagnostics(&packages, &[], &script)
            .into_iter()
            .filter(|(file, _)| file.ends_with(crate::front_end::SCRIPT_PATH))
            .map(|(_, message)| message)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        messages(
            "const a: First<\"a\"[]> = \"a\";\n\
             const b: Some<[\"a\"]> = \"a\";\n\
             const c: Twice<[\"a\", \"b\"]> = \"b\";\n\
             const d: Digits<\"v12.x\"> = [12, \"x\"];\n\
             const e: Within<[string, \"a\"]> = \"a\";\n\
             const f: Forgotten<\"a\"> = [1, {}];\n\
             const g: ForgottenInTuple<[1, 2]> = [1, {}];"
        ),
        Vec::<String>::new()
    );
    let never = |of: &str| format!("Type '{of}' is not assignable to type 'never'.");
    assert_eq!(
        messages(
            "const a: First<1[]> = 1;\n\
             const b: Some<[2]> = 2;\n\
             const c: Twice<[\"a\", 3]> = 3;\n\
             const d: Digits<\"vx.x\"> = 4;\n\
             const e: Within<[string, 5]> = 5;\n\
             const f: Forgotten<\"a\"> = [\"a\", 1];"
        ),
        [
            never("1"),
            never("2"),
            never("3"),
            never("4"),
            never("5"),
            "Type 'string' is not assignable to type 'number'.".to_string(),
        ]
    );
}

#[test]
fn an_infer_clause_of_an_odd_declaration_renders() {
    // What a hand-built declaration may hold: more or fewer constraints
    // than names, a name twice, constraints that name each other, and the
    // names the renderer reserves or cannot write.
    let var = |name: &str| Type::TypeVar(name.to_string());
    let array = |name: &str| Some(Type::Array(Box::new(var(name))));
    let mut forms = infer_forms(vec![
        (
            "Twice",
            required_tuple(vec![var("N"), var("N")]),
            vec![("N", Some(Type::String)), ("N", Some(Type::Number))],
            var("N"),
        ),
        (
            "Cycle",
            required_tuple(vec![var("A"), var("B")]),
            vec![("A", array("B")), ("B", array("A"))],
            var("B"),
        ),
        (
            "Names",
            required_tuple(vec![
                var("__submilli_infer"),
                var("__submilli_infer_0"),
                var("globalThis"),
                var(""),
                var("a-b"),
            ]),
            vec![
                ("__submilli_infer", array("__submilli_infer_0")),
                ("__submilli_infer_0", array("a-b")),
                ("globalThis", array("")),
                ("", Some(Type::String)),
                ("a-b", array("globalThis")),
            ],
            var("a-b"),
        ),
        (
            "Fewer",
            required_tuple(vec![var("A"), var("B")]),
            vec![("A", Some(Type::String)), ("B", Some(Type::Number))],
            var("A"),
        ),
        (
            "More",
            required_tuple(vec![var("A"), var("B")]),
            vec![("A", Some(Type::String)), ("B", None)],
            var("A"),
        ),
    ]);
    for (name, length) in [("Fewer", 1), ("More", 4)] {
        let Some(submilli_front_end::TypeSymbol {
            kind:
                TypeKind::Alias {
                    ty:
                        Type::Conditional {
                            infer_constraints, ..
                        },
                    ..
                },
            ..
        }) = forms.types.get_mut(name)
        else {
            panic!("{name}");
        };
        infer_constraints.resize(length, Some(Type::Number));
    }
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&forms);
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let text: String = scope
        .files()
        .iter()
        .map(|file| file.text.as_str())
        .collect();
    let both = "T extends [infer A extends string, infer B] ? A : never";
    assert_eq!(text.matches(both).count(), 2, "{text}");
    // Clean TypeScript, but what a circular constraint is to it.
    let mut found = library_diagnostics(&packages, &[]);
    let clean = library_diagnostics(&runtime.packages(), &[]);
    found.retain(|diagnostic| !clean.contains(diagnostic));
    assert_eq!(found, []);
}

#[test]
fn a_chain_of_aliases_in_a_template_is_within_the_renderers_bound() {
    // Past `MAX_DEPTH` aliases the template is a type nothing relates to;
    // the package is still rendered.
    use submilli_front_end::{FileId, Span, TypeSymbol};
    const CHAIN: &str = "@acme/chain";
    let mut package = PackageDeclaration::with_package(CHAIN);
    let next = |index: usize| Type::AliasRef {
        mangled: submilli_front_end::mangle::package_symbol(CHAIN, &format!("C{index}")),
        package: submilli_front_end::Package(CHAIN.to_string()),
        name: format!("C{index}"),
        args: vec![Type::TypeVar("T".to_string())],
    };
    let mut alias = |name: String, ty: Type| {
        let symbol = TypeSymbol {
            name: name.clone(),
            mangled_name: submilli_front_end::mangle::package_symbol(CHAIN, &name),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters {
                    names: vec!["T".to_string()],
                    constraints: Box::default(),
                    defaults: Box::default(),
                },
                ty,
                doc: None,
            },
            type_only: false,
        };
        package.types.insert(name, symbol);
    };
    for index in 0..1_200 {
        alias(format!("C{index}"), next(index + 1));
    }
    alias(
        "C1200".to_string(),
        Type::KeyOf(Box::new(Type::TypeVar("T".to_string()))),
    );
    alias(
        "X".to_string(),
        Type::TemplateLiteral {
            parts: vec!["x".to_string(), String::new()],
            substitutions: vec![next(0)],
        },
    );
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&package);
    assert!(GlobalScope::new(&packages, &[]).is_ok());
}

#[test]
fn many_constrained_infer_names_render_in_linear_time() {
    // 30,000 names, each of a constraint that names the next one, and each
    // used 4 times: a constraint is written once and its alias names what
    // it names alone.
    let names: Vec<String> = (0..30_000).map(|index| format!("I{index}")).collect();
    let uses = names
        .iter()
        .flat_map(|name| std::iter::repeat_n(Type::TypeVar(name.clone()), 4))
        .collect();
    let infers = names
        .iter()
        .zip(names.iter().skip(1).chain(names.first()))
        .map(|(name, next)| {
            let bound = Type::Array(Box::new(Type::TypeVar(next.clone())));
            (name.as_str(), Some(bound))
        })
        .collect();
    let forms = infer_forms(vec![("Many", required_tuple(uses), infers, Type::Number)]);
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&forms);
    let started = std::time::Instant::now();
    assert!(GlobalScope::new(&packages, &[]).is_ok());
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

/// A caller's package of the class forms the re-pin of INT-123 brings
/// (D-703): private names and abstract members (SUB-2503, SUB-2507), and a
/// class beside a value of its name (SUB-2580's form).
fn class_forms() -> PackageDeclaration {
    use submilli_front_end::{AccessorSig, FieldSig, FileId, Span, TypeSymbol, ValueSymbol};
    const CLASSES: &str = "@acme/classes";
    let mangled = |name: &str| submilli_front_end::mangle::package_symbol(CLASSES, name);
    let method = |ret: Type| MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let field = |ty: Type| FieldSig {
        ty,
        visibility: Visibility::Public,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        private_name: false,
        inherited_from: None,
        doc: None,
    };
    let private = |ty: Type| FieldSig {
        private_name: true,
        ..field(ty)
    };
    let getter =
        |name: &str, ret_ty: Type, private_name: bool, abstract_member: bool| AccessorSig::Getter {
            name: name.to_string(),
            ret_ty,
            private_name,
            abstract_member,
        };
    let class = |name: &str,
                 fields: Vec<(&str, FieldSig)>,
                 methods: Vec<(&str, MethodSig)>,
                 accessors: Vec<AccessorSig>| TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(name),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Class {
            abstract_class: false,
            generics: GenericParameters::default(),
            fields: fields
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            narrowing_checks: BTreeMap::new(),
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            method_visibility: BTreeMap::new(),
            accessors,
            constructor: Vec::new(),
            constructor_visibility: Visibility::Public,
            statics: BTreeMap::new(),
            static_visibility: BTreeMap::new(),
            static_fields: BTreeMap::new(),
            extends: None,
            implements: Vec::new(),
            doc: None,
            static_accessors: Vec::new(),
        },
        type_only: false,
    };
    let class_ref = |name: &str| Type::ClassRef {
        mangled: mangled(name),
        package: Package(CLASSES.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    };
    let function = |name: &str, ret: Type| ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(name),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params: Vec::new(),
            ret,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    };
    let mut declaration = PackageDeclaration::with_package(CLASSES);
    // An abstract class of private names of every kind of member.
    let mut shape = class(
        "Shape",
        vec![("a", field(Type::Number)), ("#x", private(Type::Number))],
        vec![
            (
                "area",
                MethodSig {
                    abstract_member: true,
                    ..method(Type::Number)
                },
            ),
            (
                "#p",
                MethodSig {
                    private_name: true,
                    ..method(Type::Number)
                },
            ),
        ],
        vec![
            getter("v", Type::Number, false, true),
            getter("#g", Type::Number, true, false),
        ],
    );
    if let TypeKind::Class {
        static_fields,
        statics,
        static_accessors,
        ..
    } = &mut shape.kind
    {
        static_accessors.push(submilli_front_end::StaticAccessorSig {
            accessor: AccessorSig::Getter {
                abstract_member: false,
                private_name: true,
                name: "#sa".to_string(),
                ret_ty: Type::Number,
            },
            function: submilli_front_end::mangle::static_member(&mangled("Shape"), "#sa#<get>"),
            visibility: Visibility::Private,
            inherited_from: None,
            reads_this: false,
            doc: None,
        });
        static_fields.insert("#s".to_string(), private(Type::Number));
        statics.insert(
            "#t".to_string(),
            MethodSig {
                private_name: true,
                ..method(Type::Number)
            },
        );
    }
    declaration.types.insert("Shape".to_string(), shape);
    // A class of a private name alone, nominal by it.
    declaration.types.insert(
        "Plain".to_string(),
        class(
            "Plain",
            vec![("a", field(Type::Number)), ("#x", private(Type::Number))],
            Vec::new(),
            Vec::new(),
        ),
    );
    // A class of one private-name member of each other kind: a method, a
    // static field, a static method, an accessor and a static accessor;
    // each is declared, so `#private;` (I-644's other arms).
    let only_private = |name: &str| {
        let mut entry = class(name, Vec::new(), Vec::new(), Vec::new());
        if let TypeKind::Class {
            methods,
            static_fields,
            statics,
            accessors,
            static_accessors,
            ..
        } = &mut entry.kind
        {
            let private_method = MethodSig {
                private_name: true,
                ..method(Type::Number)
            };
            match name {
                "PrivateMethod" => {
                    methods.insert("#m".to_string(), private_method);
                }
                "PrivateStaticField" => {
                    static_fields.insert("#s".to_string(), private(Type::Number));
                }
                "PrivateStaticMethod" => {
                    statics.insert("#t".to_string(), private_method);
                }
                "PrivateAccessor" => accessors.push(getter("#g", Type::Number, true, false)),
                _ => static_accessors.push(submilli_front_end::StaticAccessorSig {
                    accessor: getter("#sa", Type::Number, true, false),
                    function: submilli_front_end::mangle::static_member(
                        &mangled(name),
                        "#sa#<get>",
                    ),
                    visibility: Visibility::Private,
                    inherited_from: None,
                    reads_this: false,
                    doc: None,
                }),
            }
        }
        entry
    };
    for name in [
        "PrivateMethod",
        "PrivateStaticField",
        "PrivateStaticMethod",
        "PrivateAccessor",
        "PrivateStaticAccessor",
    ] {
        declaration
            .types
            .insert(name.to_string(), only_private(name));
    }
    // A class whose private names are its auto-accessors' storages alone
    // (D-758): TypeScript's declaration emit writes no `#private;` for them
    // (I-644).
    let mut stored = class(
        "Stored",
        vec![("#v accessor storage", private(Type::Number))],
        Vec::new(),
        vec![getter("v", Type::Number, false, false)],
    );
    if let TypeKind::Class { static_fields, .. } = &mut stored.kind {
        static_fields.insert("#w accessor storage".to_string(), private(Type::Number));
    }
    declaration.types.insert("Stored".to_string(), stored);
    // A class abstract by an abstract method alone, and one by an abstract
    // accessor alone: each arm of the abstract-class decision.
    declaration.types.insert(
        "OnlyMethod".to_string(),
        class(
            "OnlyMethod",
            Vec::new(),
            vec![(
                "m",
                MethodSig {
                    abstract_member: true,
                    ..method(Type::Number)
                },
            )],
            Vec::new(),
        ),
    );
    declaration.types.insert(
        "OnlyGetter".to_string(),
        class(
            "OnlyGetter",
            Vec::new(),
            Vec::new(),
            vec![getter("q", Type::Number, false, true)],
        ),
    );
    declaration.types.insert(
        "Base".to_string(),
        class(
            "Base",
            vec![("b", field(Type::Number))],
            Vec::new(),
            Vec::new(),
        ),
    );
    // A class beside a value of its name: an optional method's field, a
    // getter of no field, a method that is not public, a base.
    let mut beside = class(
        "W",
        vec![(
            "f",
            FieldSig {
                optional: true,
                method: true,
                ..field(Type::Function {
                    generics: GenericParameters::default(),
                    params: Vec::new(),
                    optional: 0,
                    ret: Box::new(Type::Number),
                    predicate: None,
                    has_rest: false,
                })
            },
        )],
        vec![
            ("run", method(Type::Number)),
            ("p", method(Type::Number)),
            (
                "#pm",
                MethodSig {
                    private_name: true,
                    ..method(Type::Number)
                },
            ),
        ],
        vec![
            getter("g", Type::String, false, false),
            getter("#pg", Type::String, true, false),
        ],
    );
    if let TypeKind::Class {
        method_visibility,
        extends,
        ..
    } = &mut beside.kind
    {
        method_visibility.insert("p".to_string(), Visibility::Private);
        *extends = Some(ClassExtends::plain(mangled("Base")));
    }
    declaration.types.insert("W".to_string(), beside);
    declaration.values.insert(
        "W".to_string(),
        ValueSymbol {
            name: "W".to_string(),
            mangled_name: mangled("W"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: Type::Number,
                doc: None,
            },
            type_only: false,
        },
    );
    for (name, class) in [("make", "Shape"), ("plain", "Plain"), ("w", "W")] {
        declaration
            .values
            .insert(name.to_string(), function(name, class_ref(class)));
    }
    declaration
}

#[test]
fn the_class_forms_of_the_repin_render_as_typescript_declares_them() {
    // D-703: an abstract member is `abstract`, and its class; private names
    // are the one `#private;` and no member; a class beside a value of its
    // name is an interface of its public members beside the value.
    let runtime = RuntimeDeclarations::read().unwrap();
    let forms = class_forms();
    let base = library_diagnostics(&runtime.packages(), &[]);
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(&forms);
    assert_eq!(library_diagnostics(&packages, &[]), base);
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    let text: String = scope
        .files()
        .iter()
        .map(|file| file.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "export abstract class Shape {\n#private;\n",
        "abstract get v(): number;\n",
        "abstract area(): number;\n",
        "export abstract class OnlyMethod {\n",
        "export abstract class OnlyGetter {\n",
        "export class Plain {\n#private;\n",
        "export class Stored {\nconstructor",
        "export class PrivateMethod {\n#private;\n",
        "export class PrivateStaticField {\n#private;\n",
        "export class PrivateStaticMethod {\n#private;\n",
        "export class PrivateAccessor {\n#private;\n",
        "export class PrivateStaticAccessor {\n#private;\n",
        "export interface W extends globalThis.",
        "f?(): number;\nget g(): string;\nrun(): number;\n}",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
    // No private member of any kind, in the package's module.
    let module = text
        .split("declare module \"@acme/classes\" {")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .unwrap();
    for name in [
        "#x", "#p", "#g", "#s", "#t", "#sa", "#pm", "#pg", "#v", "#w",
    ] {
        assert!(!module.contains(name), "{name} in\n{module}");
    }
    // What a script reads of them, as TypeScript reads such declarations.
    // (Past the library's own, where upstream's rules differ.)
    let errors = |script: &str| -> Vec<String> {
        program_diagnostics(&packages, &[], script)
            .into_iter()
            .filter(|diagnostic| !base.contains(diagnostic))
            .map(|(_, text)| text)
            .collect()
    };
    for clean in [
        "import { make } from \"@acme/classes\";\nconst n: number = make().a + make().area() + make().v;\nexport {};",
        "import { w, Base, W } from \"@acme/classes\";\nconst n: number = w().run() + w().b + (w().f?.() ?? 0) + W;\nconst g: string = w().g;\nconst b: Base = w();\nexport {};",
    ] {
        assert_eq!(errors(clean), Vec::<String>::new(), "{clean}");
    }
    for (script, expected) in [
        (
            "import { Shape } from \"@acme/classes\";\nconst s = new Shape();\nexport {};",
            "Cannot create an instance of an abstract class.",
        ),
        (
            "import { Shape } from \"@acme/classes\";\nclass D extends Shape {}\nexport {};",
            "is missing implementations for the following members of 'Shape': 'v', 'area'.",
        ),
        (
            "import { plain } from \"@acme/classes\";\nconst x = plain()[\"#x\"];\nexport {};",
            "#x",
        ),
        (
            "import { Plain } from \"@acme/classes\";\nconst p: Plain = { a: 1 };\nexport {};",
            "'#private'",
        ),
        (
            "import { w } from \"@acme/classes\";\nconst n: number = w().p();\nexport {};",
            "Property 'p' does not exist",
        ),
        // The interface is the package's class (`class_interfaces`, by the
        // module's file and its path, the module's name no part of it): a
        // copy of its members with a class's instance (no plain object,
        // which O-32 would reject) is no instance of it (O-30, D-924).
        (
            "import { W } from \"@acme/classes\";\ntype Copy = { [P in keyof W]: W[P] };\nclass Holder {\n  h = 1;\n}\nexport function f(c: Copy & Holder): number {\n  const x: W = c;\n  return x.run();\n}\n",
            "Type 'Copy & Holder' is not assignable to type 'W'.",
        ),
    ] {
        let found = errors(script);
        assert!(
            found.iter().any(|text| text.contains(expected)),
            "{script}: {found:?}"
        );
    }
}

#[test]
fn a_class_beside_a_value_is_an_interface_only_where_the_value_is_rendered() {
    // D-703: in a namespace too (`NS.W`); where the value is not rendered
    // (a key no binding is, `a-b`; a package of types only, a transitive
    // one), the class is a class, and no duplicate (TS2300) is written.
    use submilli_front_end::{FileId, NamespaceSymbol, Span, ValueSymbol};
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut forms = class_forms();
    let class_of = |forms: &PackageDeclaration, key: &str| forms.types[key].clone();
    let value_of = |forms: &PackageDeclaration, key: &str| ValueSymbol {
        name: key.to_string(),
        ..forms.values["W"].clone()
    };
    let mut namespace = NamespaceSymbol {
        name: "NS".to_string(),
        mangled_prefix: submilli_front_end::mangle::package_symbol("@acme/classes", "NS"),
        declaration_span: Span::at(FileId(0)),
        values: BTreeMap::new(),
        types: BTreeMap::new(),
        namespaces: BTreeMap::new(),
        doc: None,
    };
    for key in ["W", "a-b"] {
        namespace
            .types
            .insert(key.to_string(), class_of(&forms, "Plain"));
        namespace
            .values
            .insert(key.to_string(), value_of(&forms, key));
    }
    forms.namespaces.insert("NS".to_string(), namespace);
    let render = |direct: bool| {
        let mut packages: Vec<&PackageDeclaration> = runtime.packages();
        let transitive: Vec<&PackageDeclaration> = if direct {
            packages.push(&forms);
            Vec::new()
        } else {
            vec![&forms]
        };
        let base = library_diagnostics(&runtime.packages(), &[]);
        assert_eq!(
            library_diagnostics(&packages, &transitive),
            base,
            "{direct}"
        );
        let scope = GlobalScope::new(&packages, &transitive).unwrap();
        scope
            .files()
            .iter()
            .map(|file| file.text.clone())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let direct = render(true);
    for expected in [
        "export interface W extends globalThis.",
        "_NS {\ninterface W {\na: number;\n}\nclass __submilli_name_612d62 {\n#private;\nconstructor();\na: number;\n}\nconst W: number;\n}",
    ] {
        assert!(direct.contains(expected), "no `{expected}` in\n{direct}");
    }
    let transitive = render(false);
    // Of a package of types only, `W` is a class (a hidden one, its
    // private method `private`), the module's export its type.
    let module = transitive
        .split("declare module \"@acme/classes\" {")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .unwrap();
    assert!(module.contains("export type { W };"), "{module}");
    assert!(
        transitive.contains("_W extends globalThis.__submilli_parent_")
            && transitive.contains("private p(): number;\nrun(): number;\n}")
            && !transitive.contains("interface W extends"),
        "{transitive}"
    );
}

/// A caller's package `@acme/chain` of the classes `classes`: each its key,
/// the key of its parent and its methods (name, abstract). Each class's
/// mangled name is its key's, or `twin`'s where it names one.
fn chain_package(classes: Vec<(String, Option<&str>, Vec<(String, bool)>)>) -> PackageDeclaration {
    use submilli_front_end::{FileId, Span, TypeSymbol};
    const CHAIN: &str = "@acme/chain";
    let mangled = |name: &str| {
        let name = name.strip_suffix("_twin").unwrap_or(name);
        submilli_front_end::mangle::package_symbol(CHAIN, name)
    };
    let method = |abstract_member: bool| MethodSig {
        abstract_member,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret: Type::Number,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let mut declaration = PackageDeclaration::with_package(CHAIN);
    for (name, parent, methods) in classes {
        let symbol = TypeSymbol {
            name: name.clone(),
            mangled_name: mangled(&name),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Class {
                abstract_class: false,
                generics: GenericParameters::default(),
                fields: BTreeMap::new(),
                narrowing_checks: BTreeMap::new(),
                methods: methods
                    .into_iter()
                    .map(|(name, is_abstract)| (name, method(is_abstract)))
                    .collect(),
                method_visibility: BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: Visibility::Public,
                statics: BTreeMap::new(),
                static_visibility: BTreeMap::new(),
                static_fields: BTreeMap::new(),
                extends: parent.map(|parent| ClassExtends::plain(mangled(parent))),
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
            type_only: false,
        };
        declaration.types.insert(name, symbol);
    }
    declaration
}

/// The files `GlobalScope` renders of the runtime's packages and `extra`.
fn rendered_with(extra: &PackageDeclaration) -> String {
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    packages.push(extra);
    let scope = GlobalScope::new(&packages, &[]).unwrap();
    scope
        .files()
        .iter()
        .map(|file| file.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_chain_implementing_abstract_members_one_by_one_is_decided_in_linear_memory() {
    // `A` of 20,000 abstract methods, and a chain below it whose `B<i>`
    // implements the method `m<i - 1>`: each class but the last inherits
    // one it does not implement, so is `abstract` (I-639). Decided in one
    // walk that holds each name's declarations on the path (D-761), not a
    // set of open names per class, which held 200 million names (3.1 GB
    // at 12,000; this test peaks at 320 MB, the runtime's declarations
    // most of it).
    const N: usize = 20_000;
    let abstract_methods = (0..N).map(|index| (format!("m{index}"), true)).collect();
    let mut classes = vec![("A".to_string(), None, abstract_methods)];
    let names: Vec<String> = (0..=N)
        .map(|index| {
            if index == 0 {
                "A".to_string()
            } else {
                format!("B{index}")
            }
        })
        .collect();
    for (index, pair) in names.windows(2).enumerate() {
        if let [parent, name] = pair {
            classes.push((
                name.clone(),
                Some(parent.as_str()),
                vec![(format!("m{index}"), false)],
            ));
        }
    }
    let package = chain_package(classes);
    let started = std::time::Instant::now();
    let text = rendered_with(&package);
    let elapsed = started.elapsed();
    for expected in [
        "export abstract class B1 extends ",
        "export abstract class B19999 extends ",
        "export class B20000 extends ",
    ] {
        assert!(text.contains(expected), "no `{expected}`");
    }
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_circle_of_parents_is_decided() {
    // A circle of parents (`X` and `Y`, TypeScript's TS2506) is entered at
    // `X`, where a walk up from `E` first meets itself: `E` below `X`
    // leaves `X`'s abstract `m` open; `Y` implements it.
    let package = chain_package(vec![
        ("E".to_string(), Some("X"), Vec::new()),
        ("X".to_string(), Some("Y"), vec![("m".to_string(), true)]),
        ("Y".to_string(), Some("X"), vec![("m".to_string(), false)]),
    ]);
    let text = rendered_with(&package);
    for expected in [
        "export abstract class E extends ",
        "export class Y extends ",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
}

#[test]
fn a_class_declared_abstract_renders_abstract_whatever_its_members() {
    // `abstract_class` (CD-043, I-639): of no member, and of members that
    // are all concrete; a class below one is what it says itself.
    let mut package = chain_package(vec![
        ("Empty".to_string(), None, Vec::new()),
        ("Full".to_string(), None, vec![("m".to_string(), false)]),
        ("Below".to_string(), Some("Full"), Vec::new()),
        ("Plain".to_string(), None, Vec::new()),
    ]);
    for name in ["Empty", "Full"] {
        if let Some(TypeKind::Class { abstract_class, .. }) =
            package.types.get_mut(name).map(|symbol| &mut symbol.kind)
        {
            *abstract_class = true;
        }
    }
    let text = rendered_with(&package);
    for expected in [
        "export abstract class Empty {",
        "export abstract class Full {",
        "export class Below extends ",
        "export class Plain {",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
}

/// The text of the module `@acme/chain` of `package`, exported to a
/// program directly or, not `direct`, for its types only.
fn chain_module(package: &PackageDeclaration, direct: bool) -> String {
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut packages: Vec<&PackageDeclaration> = runtime.packages();
    let transitive: Vec<&PackageDeclaration> = if direct {
        packages.push(package);
        Vec::new()
    } else {
        vec![package]
    };
    let scope = GlobalScope::new(&packages, &transitive).unwrap();
    let marker = "declare module \"@acme/chain\" {";
    let file = scope
        .files()
        .iter()
        .find(|file| file.text.contains(marker))
        .unwrap();
    file.text.clone()
}

#[test]
fn a_class_of_several_keys_is_declared_once() {
    // `export { C, C as C_twin, C as "c.d" }`: one class, whose private
    // members make two declarations two types (INT-137).
    let mut package = chain_package(vec![
        ("C".to_string(), None, Vec::new()),
        ("C_twin".to_string(), None, Vec::new()),
        ("a b".to_string(), None, Vec::new()),
        ("a b_twin".to_string(), None, Vec::new()),
    ]);
    for key in ["c.d", "c#d"] {
        let class = package.types["C"].clone();
        package.types.insert(key.to_string(), class);
    }
    let direct = chain_module(&package, true);
    for expected in [
        "export class C {",
        "export { C as C_twin };",
        "export { C as \"c.d\" };",
        "export { C as \"c#d\" };",
        " as \"a b\" };",
        " as \"a b_twin\" };",
    ] {
        assert!(direct.contains(expected), "no `{expected}` in\n{direct}");
    }
    assert_eq!(direct.matches("class ").count(), 1, "{direct}");
    // The two keys that are no identifiers import one hidden class.
    let hidden = |text: &str| -> Vec<String> {
        text.lines()
            .filter_map(|line| line.strip_prefix("import "))
            .filter_map(|import| Some(import.split_once(" = ")?.1.to_string()))
            .collect()
    };
    let imported = hidden(&direct);
    assert_eq!(imported.len(), 2, "{direct}");
    assert_eq!(imported[0], imported[1]);
    // A package of types only: every key is of a hidden class, one each.
    let imported = hidden(&chain_module(&package, false));
    assert_eq!(imported.len(), 6);
    assert_eq!(
        imported
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2
    );
}

#[test]
fn a_key_that_mirrors_a_namespace_s_type_is_no_export_and_any_other_is() {
    // `NamespaceSymbol`: a namespace's types are mirrored into `types`
    // under the namespace's name, a `.` (or the prelude's `#`) and theirs.
    use submilli_front_end::{FileId, NamespaceSymbol, Span};
    let mut package = chain_package(vec![
        ("C".to_string(), None, Vec::new()),
        ("D".to_string(), None, Vec::new()),
    ]);
    let (class, other) = (package.types["C"].clone(), package.types["D"].clone());
    let namespace = |name: &str, types: &[&str], namespaces| NamespaceSymbol {
        name: name.to_string(),
        mangled_prefix: submilli_front_end::mangle::package_symbol("@acme/chain", name),
        declaration_span: Span::at(FileId(0)),
        values: BTreeMap::new(),
        types: types
            .iter()
            .map(|key| ((*key).to_string(), class.clone()))
            .collect(),
        namespaces,
        doc: None,
    };
    let inner = BTreeMap::from([("In".to_string(), namespace("In", &["B"], BTreeMap::new()))]);
    package
        .namespaces
        .insert("Ns".to_string(), namespace("Ns", &["A"], inner));
    for key in ["Ns.A", "Ns#A", "Ns.In.B"] {
        package.types.insert(key.to_string(), class.clone());
    }
    for key in ["Ns.B", "Ns.In", "Ns.In.A", "Other.A", "In.B", "."] {
        package.types.insert(key.to_string(), other.clone());
    }
    let text = chain_module(&package, true);
    let exported: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("export { D as "))
        .filter_map(|rest| rest.strip_suffix(" };"))
        .collect();
    assert_eq!(
        exported,
        [
            "\".\"",
            "\"In.B\"",
            "\"Ns.B\"",
            "\"Ns.In\"",
            "\"Ns.In.A\"",
            "\"Other.A\""
        ]
    );
    assert!(!text.contains("export { C as "), "{text}");
}

#[test]
fn a_class_of_many_keys_is_exported_in_linear_time() {
    // One class of 40,000 keys, half of them identifiers, and a key of
    // 200,000 dots: the class's declaration is found by its mangled name,
    // and a key is walked no further than its first name of no namespace.
    let mut package = chain_package(vec![("C".to_string(), None, Vec::new())]);
    let class = package.types["C"].clone();
    for index in 0..20_000 {
        package.types.insert(format!("C{index}"), class.clone());
        package.types.insert(format!("C.{index}"), class.clone());
    }
    package.types.insert(".".repeat(200_000), class);
    let started = std::time::Instant::now();
    let text = chain_module(&package, true);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(text.matches("class ").count(), 1);
    assert_eq!(text.matches("export { C as ").count(), 40_001);
    // A key as long as a program is written once, before the others or not.
    let long = "A".repeat(200_000);
    let mut keys: Vec<String> = (0..2_000).map(|index| format!("k{index}")).collect();
    keys.push(long.clone());
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let text = chain_module(&class_under(&keys), true);
    assert_eq!(text.matches(&long).count(), 1);
}

/// The declaration of a class `C`, exported under each of `keys`.
fn class_under(keys: &[&str]) -> PackageDeclaration {
    let mut package = chain_package(vec![("C".to_string(), None, Vec::new())]);
    let class = package.types.remove("C").unwrap();
    for key in keys {
        package.types.insert((*key).to_string(), class.clone());
    }
    package
}

/// `package` with a value `const <key>: number`.
fn with_value(mut package: PackageDeclaration, key: &str) -> PackageDeclaration {
    use submilli_front_end::{FileId, Span};
    let value = submilli_front_end::ValueSymbol {
        name: key.to_string(),
        mangled_name: submilli_front_end::mangle::package_symbol("@acme/chain", key),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Const {
            ty: Type::Number,
            doc: None,
        },
        type_only: false,
    };
    package.values.insert(key.to_string(), value);
    package
}

#[test]
fn a_class_exported_under_other_names_is_declared_under_its_own() {
    // `class C {}`, `export { C as B, C as D }`: `C` is no export, and the
    // module names itself by it.
    let text = chain_module(&class_under(&["B", "D"]), true);
    for expected in ["\nclass C {", "export { C as B };", "export { C as D };"] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
    // Its own name first where it is a key, whatever the order of the keys.
    let text = chain_module(&class_under(&["B", "C"]), true);
    assert!(text.contains("\nexport class C {"), "{text}");
    assert!(text.contains("export { C as B };"), "{text}");
    // Where the module binds its name to something else (a type, one
    // exported as a type alone, a value), a namespace of a reserved name
    // declares it by its name.
    let named = |mangled: submilli_front_end::MangledName, kind: Option<TypeKind>, type_only| {
        let mut package = class_under(&["B", "D"]);
        let mut other = package.types["B"].clone();
        other.mangled_name = mangled;
        other.type_only = type_only;
        if let Some(kind) = kind {
            other.kind = kind;
        }
        package.types.insert("C".to_string(), other);
        package
    };
    let alias = TypeKind::Alias {
        generics: GenericParameters::default(),
        ty: Type::Number,
        doc: None,
    };
    let other = submilli_front_end::mangle::package_symbol("@acme/chain", "Other");
    let another_c = submilli_front_end::mangle::package_module_symbol("@acme/chain", "m", "C");
    for (package, binds) in [
        (named(other, Some(alias), false), "export type C = "),
        (named(another_c.clone(), None, true), "import C = "),
        (named(another_c.clone(), None, false), "export class C {"),
        (
            with_value(class_under(&["B", "D"]), "C"),
            "export const C: number",
        ),
    ] {
        let text = chain_module(&package, true);
        for expected in [
            binds,
            "_C {\nclass C {",
            "export { __submilli_own_0 as B };",
            "export { __submilli_own_0 as D };",
        ] {
            assert!(text.contains(expected), "no `{expected}` in\n{text}");
        }
        assert!(!text.contains("\nclass C {\n}\nexport"), "{text}");
    }
    // One exported as a type alone under its own name is one class with its
    // other key's.
    let mut own_type_only = class_under(&["C", "D"]);
    own_type_only.types.get_mut("C").unwrap().type_only = true;
    let text = chain_module(&own_type_only, true);
    for expected in ["\nclass C {", "export type { C };", "export { C as D };"] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
    // Two classes of one name, of two modules.
    let mut two = class_under(&["B"]);
    let mut second = two.types["B"].clone();
    second.mangled_name = another_c;
    two.types.insert("D".to_string(), second);
    let text = chain_module(&two, true);
    for expected in [
        "\nclass C {",
        "export { C as B };",
        "_C {\nclass C {",
        "export { __submilli_own_1 as D };",
    ] {
        assert!(text.contains(expected), "no `{expected}` in\n{text}");
    }
}

#[test]
fn a_value_beside_a_key_of_a_class_leaves_its_other_keys_the_class() {
    // A class beside a value of its key is an interface there (D-703), and
    // the class under its other keys; the files are TypeScript's.
    let runtime = RuntimeDeclarations::read().unwrap();
    for (beside, class, declared) in [
        ("C", "D", "_C {\nclass C {"),
        ("D", "C", "\nexport class C {"),
    ] {
        let package = with_value(class_under(&["C", "D"]), beside);
        let text = chain_module(&package, true);
        assert!(
            text.contains(&format!("export interface {beside} {{")),
            "{text}"
        );
        assert!(text.contains(declared), "{text}");
        let mut packages: Vec<&PackageDeclaration> = runtime.packages();
        packages.push(&package);
        let script = format!(
            "import {{ C, D }} from \"@acme/chain\";\nconst made: {class} = new {class}();\nconst value: number = {beside};\nexport {{ made, value }};"
        );
        let found: Vec<(String, String)> = program_diagnostics(&packages, &[], &script)
            .into_iter()
            .filter(|(file, _)| !file.contains("globals") && !file.contains("internal"))
            .collect();
        assert_eq!(found, [], "{text}");
    }
}

/// The package `name` that exports each of `keys` as the number enum
/// `<owner>#<own>`, of one member.
fn enum_package(name: &str, owner: &str, keys: &[(String, String)]) -> PackageDeclaration {
    let mut package = chain_package(vec![("C".to_string(), None, Vec::new())]);
    package.package_name = name.to_string().into();
    let class = package.types.remove("C").unwrap();
    for (key, own) in keys {
        let mut symbol = class.clone();
        symbol.name = key.clone();
        symbol.mangled_name = submilli_front_end::mangle::package_symbol(owner, own);
        symbol.kind = TypeKind::NumberEnum {
            variants: vec![("A".to_string(), 1.0)],
            doc: None,
        };
        package.types.insert(key.clone(), symbol);
    }
    package
}

/// The text of the scope's file of each of `packages`, and its internal
/// file's, over the runtime's declarations and the type-only `transitive`.
fn package_texts(
    packages: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> (Vec<String>, String) {
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut all: Vec<&PackageDeclaration> = runtime.packages();
    all.extend(packages);
    let scope = GlobalScope::new(&all, transitive).unwrap();
    let texts = packages
        .iter()
        .map(|package| {
            let name = format!(".{}.d.ts", super::file_safe(&package.package_name));
            scope
                .files()
                .iter()
                .find(|file| file.name.ends_with(&name))
                .unwrap()
                .text
                .clone()
        })
        .collect();
    (texts, scope.files()[super::INTERNAL_INDEX].text.clone())
}

#[test]
fn an_enum_several_packages_export_is_declared_by_its_own() {
    let one = |key: &str| vec![(key.to_string(), "Level".to_string())];
    let lib = enum_package("@acme/lib", "@acme/lib", &one("Level"));
    // Before the enum's package in the order of the files, and after it.
    let a = enum_package("@acme/a", "@acme/lib", &one("Rank"));
    let z = enum_package("@acme/z", "@acme/lib", &one("x-y"));
    let (texts, internal) = package_texts(&[&a, &lib, &z], &[]);
    let [a_text, lib_text, z_text] = texts.as_slice() else {
        panic!("three files");
    };
    assert!(lib_text.contains("\nexport enum Level {"), "{lib_text}");
    assert!(!format!("{a_text}{z_text}{internal}").contains("enum "));
    for (text, export) in [(a_text, " as Rank };"), (z_text, " as \"x-y\" };")] {
        assert!(text.contains("import { Level as "), "{text}");
        assert!(text.contains(" } from \"@acme/lib\";"), "{text}");
        assert!(text.contains(export), "{text}");
    }
    // Its package is no dependency: the hidden declaration is the one.
    let (texts, internal) = package_texts(&[&a, &z], &[&lib]);
    assert_eq!(internal.matches("\nenum Level {").count(), 1, "{internal}");
    for text in &texts {
        assert!(!text.contains("enum "), "{text}");
        assert!(text.contains(" = __submilli_hidden."), "{text}");
    }
    // No declaration of its package: the first that exports it under an
    // identifier.
    let b = enum_package("@acme/b", "@acme/lib", &one("Tier"));
    let first = enum_package("@acme/a", "@acme/lib", &one("x-y"));
    let (texts, internal) = package_texts(&[&first, &b], &[]);
    assert!(!format!("{}{internal}", texts[0]).contains("enum "));
    assert!(texts[1].contains("\nenum Level {"), "{}", texts[1]);
    assert!(texts[0].contains("import { Tier as "), "{}", texts[0]);
}

#[test]
fn an_enum_of_a_package_of_a_rooted_name_is_re_exported() {
    // An ambient module imports from no rooted name (D-138), so the module
    // that re-exports the enum is a file of its own.
    let keys = vec![("Level".to_string(), "Level".to_string())];
    let lib = enum_package("/acme/lib", "/acme/lib", &keys);
    let a = enum_package("@acme/a", "/acme/lib", &keys);
    let (texts, _) = package_texts(&[&a, &lib], &[]);
    assert!(texts[0].contains(" } from \"/acme/lib\";"), "{}", texts[0]);
    assert!(!texts[0].contains("declare module"), "{}", texts[0]);
}

#[test]
fn many_enums_many_packages_re_export_are_rendered_in_linear_time() {
    let keys: Vec<(String, String)> = (0..4_000)
        .map(|index| (format!("k{index}"), format!("E{index}")))
        .collect();
    let packages: Vec<PackageDeclaration> = (0..8)
        .map(|index| enum_package(&format!("@acme/p{index}"), "@acme/p5", &keys))
        .collect();
    let packages: Vec<&PackageDeclaration> = packages.iter().collect();
    let started = std::time::Instant::now();
    let (texts, _) = package_texts(&packages, &[]);
    let elapsed = started.elapsed();
    let declared: Vec<usize> = texts
        .iter()
        .map(|text| text.matches("\nenum ").count())
        .collect();
    assert_eq!(declared, [0, 0, 0, 0, 0, 4_000, 0, 0]);
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

/// The package `name` that exports each of `keys` as the class
/// `<owner>#<own>` and as the function `<owner>#f-<own>` under the key
/// `f_<key>`.
fn class_package(name: &str, owner: &str, keys: &[(String, String)]) -> PackageDeclaration {
    let mut package = chain_package(vec![("C".to_string(), None, Vec::new())]);
    package.package_name = name.to_string().into();
    let class = package.types.remove("C").unwrap();
    for (key, own) in keys {
        let mut symbol = class.clone();
        symbol.name = key.clone();
        symbol.mangled_name = submilli_front_end::mangle::package_symbol(owner, own);
        package.types.insert(key.clone(), symbol);
        let public = format!("f_{key}");
        package.values.insert(
            public.clone(),
            submilli_front_end::ValueSymbol {
                name: public.clone(),
                mangled_name: submilli_front_end::mangle::package_symbol(
                    owner,
                    &format!("f-{own}"),
                ),
                kind: submilli_front_end::ValueKind::Let {
                    ty: submilli_front_end::Type::Number,
                    doc: None,
                },
                declaration_span: class.declaration_span,
                type_only: false,
            },
        );
    }
    package
}

#[test]
fn a_class_and_a_value_several_packages_export_are_declared_by_their_own() {
    let one = |key: &str| vec![(key.to_string(), "Box".to_string())];
    let lib = class_package("@acme/lib", "@acme/lib", &one("Box"));
    // Before their package in the order of the files, and after it.
    let a = class_package("@acme/a", "@acme/lib", &one("Crate"));
    let z = class_package("@acme/z", "@acme/lib", &one("x-y"));
    let declares = |text: &str| (text.contains("class "), text.contains("let "));
    let (texts, internal) = package_texts(&[&a, &lib, &z], &[]);
    let found: Vec<_> = texts.iter().map(|text| declares(text)).collect();
    assert_eq!(found, [(false, false), (true, true), (false, false)]);
    assert!(!internal.contains("__submilli_hidden_2"), "{internal}");
    for (text, exports) in [
        (&texts[0], [" as Crate };", " as f_Crate };"]),
        (&texts[2], [" as \"x-y\" };", " as \"f_x-y\" };"]),
    ] {
        assert!(text.contains(" } from \"@acme/lib\";"), "{text}");
        for export in exports {
            assert!(text.contains(export), "{text}");
        }
    }
    // Their package is a type-only one: the class is the hidden one, which
    // has no value, so the first package that exports the variable has it.
    let (texts, _) = package_texts(&[&a, &z], &[&lib]);
    assert!(texts[0].contains("let "), "{}", texts[0]);
    assert!(!texts[1].contains("let "), "{}", texts[1]);
    // No declaration of their package: the first of an identifier.
    let first = class_package("@acme/a", "@acme/lib", &one("x-y"));
    let b = class_package("@acme/b", "@acme/lib", &one("Tier"));
    let (texts, _) = package_texts(&[&first, &b], &[]);
    assert_eq!(declares(&texts[0]).0, false, "{}", texts[0]);
    assert!(texts[1].contains("class Box"), "{}", texts[1]);
    assert!(texts[1].contains("as Tier };"), "{}", texts[1]);
}

#[test]
fn many_classes_and_values_many_packages_re_export_are_rendered_in_linear_time() {
    let keys: Vec<(String, String)> = (0..4_000)
        .map(|index| (format!("k{index}"), format!("E{index}")))
        .collect();
    let packages: Vec<PackageDeclaration> = (0..8)
        .map(|index| class_package(&format!("@acme/p{index}"), "@acme/p5", &keys))
        .collect();
    let packages: Vec<&PackageDeclaration> = packages.iter().collect();
    let started = std::time::Instant::now();
    let (texts, _) = package_texts(&packages, &[]);
    let elapsed = started.elapsed();
    for word in ["class ", "let "] {
        let declared: Vec<usize> = texts
            .iter()
            .map(|text| text.matches(word).count())
            .collect();
        assert_eq!(declared, [0, 0, 0, 0, 0, 4_000, 0, 0], "{word}");
    }
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}
