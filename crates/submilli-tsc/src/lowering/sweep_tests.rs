//! Every type the global scope's rendered declarations hold, lowered: the
//! runtime's prelude, host packages and standard library (INT-005).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use submilli_front_end::{FileId, Type, ValueKind};

use super::classes::ClassMemberKind;
use super::declared::MemberKind;
use super::script::Lowerer;
use crate::boundary;
use crate::front_end::{Library, SourceModule, program_options_with, submilli_options};
use crate::prelude::{Node, SyntaxKind, TypeId};
use crate::sources::text_of;

/// What a sweep of the rendered declarations found.
#[derive(Default)]
struct Sweep {
    /// How many types lowered.
    lowered: usize,
    /// The types with no lowering: where, and the checker's text.
    unexpressed: Vec<String>,
    /// How many lowered types were compared with the type their
    /// declaration holds.
    compared: usize,
    /// The lowered types that are not their declaration's type: where,
    /// the lowered type and the declared one.
    different: Vec<String>,
}

/// Lowers `t`, the type `place` holds, which its declaration writes as
/// `declared` when it is known.
fn lower(
    lowerer: &mut Lowerer<'_, '_>,
    sweep: &mut Sweep,
    place: &str,
    t: TypeId,
    declared: Option<Type>,
) {
    match lowerer.lower_type(t) {
        Ok(Some(lowered)) => {
            sweep.lowered = sweep.lowered.saturating_add(1);
            if let Some(declared) = declared {
                sweep.compared = sweep.compared.saturating_add(1);
                // (The read-only view of an array gives its callbacks the
                // array read only, `global_scope::internal`.)
                let same = if place.contains(":ReadonlyArray.") {
                    writable(&plain(&lowered)) == writable(&plain(&declared))
                } else {
                    plain(&lowered) == plain(&declared)
                };
                if !same {
                    sweep
                        .different
                        .push(format!("{place}: {lowered} / {declared}"));
                }
            }
        }
        Ok(None) => {
            let text = lowerer.type_text(t);
            sweep.unexpressed.push(format!("{place}: {text}"));
        }
        Err(limit) => sweep.unexpressed.push(format!("{place}: {limit:?}")),
    }
}

/// `ty` without what the rendered declaration does not keep: the labels
/// of aliases (the checker keeps a label only where the alias names an
/// object or a union), a refinement (read as its original), the body form
/// of a type parameter, and the order of a union's members.
fn plain(ty: &Type) -> Type {
    match ty {
        Type::Alias { ty, .. } => plain(ty),
        Type::Refined { original, .. } => plain(original),
        Type::GenericParam { name, .. } => Type::TypeVar(name.clone()),
        Type::Readonly(inner) if !matches!(**inner, Type::Array(_) | Type::Tuple(_)) => {
            plain(inner)
        }
        _ => submilli_front_end::type_size::map_children_infallible(ty, plain),
    }
}

/// `ty` with each array it holds writable.
fn writable(ty: &Type) -> Type {
    match ty {
        Type::Readonly(inner) => writable(inner),
        _ => submilli_front_end::type_size::map_children_infallible(ty, writable),
    }
}

/// The type a declaration's parameter `param` has in its function's type.
fn parameter_type(param: &submilli_front_end::Param) -> Type {
    submilli_front_end::ObjectField::widen_optional(param.is_omittable(), param.ty.clone())
}

/// Lowers the parameters' and the result's types of the signature that
/// `declaration` declares.
fn lower_signature(
    lowerer: &mut Lowerer<'_, '_>,
    sweep: &mut Sweep,
    place: &str,
    declaration: Node,
    declared: Option<(&[submilli_front_end::Param], &Type)>,
) {
    let signature = lowerer.checker.get_signature_from_declaration(declaration);
    let parameters = lowerer.checker.sig(signature).parameters.clone();
    for (index, parameter) in parameters.into_iter().enumerate() {
        let t = lowerer.checker.get_type_of_symbol(parameter);
        let declared = declared
            .and_then(|(params, _)| params.get(index))
            .map(parameter_type);
        lower(lowerer, sweep, &format!("{place}({index})"), t, declared);
    }
    let result = lowerer.checker.get_return_type_of_signature(signature);
    let declared = declared.map(|(_, ret)| ret.clone());
    lower(lowerer, sweep, &format!("{place}()"), result, declared);
}

fn name_of(lowerer: &Lowerer<'_, '_>, node: Node) -> String {
    let name = node.name(lowerer.ast);
    if name.is_nil() {
        format!("{:?}", node.kind(lowerer.ast))
    } else {
        text_of(name.text(lowerer.ast))
    }
}

/// Lowers every type the declaration `statement` of a rendered file
/// holds.
fn lower_declaration(
    lowerer: &mut Lowerer<'_, '_>,
    sweep: &mut Sweep,
    scope: &str,
    statement: Node,
) {
    let ast = lowerer.ast;
    match statement.kind(ast) {
        SyntaxKind::VariableStatement => {
            for declaration in statement
                .declaration_list(ast)
                .declarations(ast)
                .nodes(ast)
                .iter()
            {
                let place = format!("{scope}{}", name_of(lowerer, declaration));
                let symbol = lowerer.checker.get_symbol_of_declaration(declaration);
                let t = lowerer.checker.get_type_of_symbol(symbol);
                let declared = match lowerer.rendered_value(declaration).map(|value| &value.kind) {
                    Some(ValueKind::Const { ty, .. } | ValueKind::Let { ty, .. }) => {
                        Some(ty.clone())
                    }
                    _ => None,
                };
                lower(lowerer, sweep, &place, t, declared);
            }
        }
        SyntaxKind::FunctionDeclaration => {
            let place = format!("{scope}{}", name_of(lowerer, statement));
            // (Each declaration of a function is one of its signatures,
            // in order: its own, then its overloads, INT-091.)
            let symbol = lowerer.checker.get_symbol_of_declaration(statement);
            let position = lowerer
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .filter(|declared| declared.kind(ast) == SyntaxKind::FunctionDeclaration)
                .position(|declared| *declared == statement);
            let signatures = lowerer
                .rendered_value(statement)
                .and_then(|value| value.kind.function_signatures());
            let declared = signatures
                .as_ref()
                .zip(position)
                .and_then(|(signatures, position)| signatures.get(position))
                .map(|signature| (signature.params.as_slice(), &signature.ret));
            lower_signature(lowerer, sweep, &place, statement, declared);
        }
        SyntaxKind::InterfaceDeclaration | SyntaxKind::ClassDeclaration => {
            let owner = format!("{scope}{}", name_of(lowerer, statement));
            for member in statement.members(ast).iter() {
                let place = format!("{owner}.{}", name_of(lowerer, member));
                let declared = lowerer.declared_member(member).map(|member| member.kind);
                // A member of a class of the global scope (since SUB-489
                // `Map`, `RegExp`, the `Temporal` types: their classes, or
                // the interfaces the global file renders beside their
                // values), compared with the class's own.
                let class_member = match declared {
                    Some(_) => None,
                    None => {
                        let symbol = lowerer.checker.get_symbol_of_declaration(member);
                        lowerer.class_member(symbol).map(|found| found.kind)
                    }
                };
                match member.kind(ast) {
                    SyntaxKind::PropertySignature | SyntaxKind::PropertyDeclaration => {
                        let symbol = lowerer.checker.get_symbol_of_declaration(member);
                        let t = lowerer.checker.get_type_of_symbol(symbol);
                        let declared = match (declared, class_member) {
                            (Some(MemberKind::Property(property)), _) => {
                                Some(submilli_front_end::ObjectField::widen_optional(
                                    property.optional,
                                    property.ty.clone(),
                                ))
                            }
                            (
                                None,
                                Some(
                                    ClassMemberKind::Field(_, field)
                                    | ClassMemberKind::StaticField(_, field),
                                ),
                            ) => Some(submilli_front_end::ObjectField::widen_optional(
                                field.optional,
                                field.ty.clone(),
                            )),
                            _ => None,
                        };
                        lower(lowerer, sweep, &place, t, declared);
                    }
                    SyntaxKind::MethodSignature
                    | SyntaxKind::MethodDeclaration
                    | SyntaxKind::CallSignature
                    | SyntaxKind::ConstructSignature
                    | SyntaxKind::Constructor
                    | SyntaxKind::GetAccessor
                    | SyntaxKind::SetAccessor => {
                        let declared = match (declared, class_member) {
                            (Some(MemberKind::Method(_, sig)), _)
                            | (
                                None,
                                Some(
                                    ClassMemberKind::Method(_, sig)
                                    | ClassMemberKind::StaticMethod(_, sig),
                                ),
                            ) if matches!(
                                member.kind(ast),
                                SyntaxKind::MethodSignature
                                    | SyntaxKind::MethodDeclaration
                                    | SyntaxKind::CallSignature
                                    | SyntaxKind::ConstructSignature
                            ) =>
                            {
                                // (Each declaration of a method is one of
                                // its signatures, in order, D-1020.)
                                let signature =
                                    lowerer.checker.get_signature_from_declaration(member);
                                let position = lowerer.overload_position(sig, signature).unwrap();
                                std::iter::once((sig.params.as_slice(), &sig.ret))
                                    .chain(sig.overloads.iter().map(|overload| {
                                        (overload.params.as_slice(), &overload.ret)
                                    }))
                                    .nth(position)
                            }
                            _ => None,
                        };
                        lower_signature(lowerer, sweep, &place, member, declared);
                    }
                    _ => {}
                }
            }
        }
        SyntaxKind::TypeAliasDeclaration => {
            let place = format!("{scope}{}", name_of(lowerer, statement));
            let symbol = lowerer.checker.get_symbol_of_declaration(statement);
            let t = lowerer.checker.get_declared_type_of_symbol(symbol);
            lower(lowerer, sweep, &place, t, None);
        }
        SyntaxKind::ModuleDeclaration => {
            let scope = format!("{scope}{}.", name_of(lowerer, statement));
            let body = statement.body(ast);
            if !body.is_nil() && body.kind(ast) == SyntaxKind::ModuleBlock {
                for inner in body.statements(ast).iter() {
                    lower_declaration(lowerer, sweep, &scope, inner);
                }
            }
        }
        _ => {}
    }
}

/// Lowers every type of the rendered declarations of the runtime's
/// packages and `extra`.
fn sweep(extra: &[submilli_front_end::PackageDeclaration]) -> Sweep {
    let source = "function main(): number {\n  return 0;\n}\n";
    with_lowerer(source, extra, |lowerer, rendered, files| {
        lowerer.any_type_parameter = true;
        let ast = lowerer.ast;
        let mut sweep = Sweep::default();
        for (file, index) in rendered {
            let scope = format!("{}:", files[index]);
            for statement in file.statements(ast).iter() {
                lower_declaration(lowerer, &mut sweep, &scope, statement);
            }
        }
        sweep
    })
}

/// `work` given a lowerer of the checked script `source` with the
/// runtime's packages and `extra`, the rendered files with their indexes,
/// and the names of the global scope's files.
fn with_lowerer<T: Send>(
    source: &str,
    extra: &[submilli_front_end::PackageDeclaration],
    work: impl FnOnce(&mut Lowerer<'_, '_>, Vec<(Node, usize)>, Vec<String>) -> T + Send,
) -> T {
    let modules = [SourceModule {
        path: "/script.ts",
        file: FileId(0),
        text: source,
        edits: &[],
    }];
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.extend(extra);
    let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
    let resolution = crate::modules::Resolution::new(crate::modules::Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        submilli_options(),
        &resolution,
    )
    .unwrap();
    boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let files = crate::sources::Files::of(
            program,
            &modules,
            submilli_front_end::compiler_error::CompilerStage::Infer,
        )
        .unwrap();
        let root = files.roots().next().unwrap();
        let ast = pool.program().ast();
        let library = super::declared::Library::new(pool.program(), &scope);
        let rendered = library.rendered_files();
        let names = scope
            .files()
            .iter()
            .map(|file| file.name.to_string())
            .collect();
        let covering = super::covering::Covering::default();
        let modules =
            super::module_set::ModuleSet::script("main", root, files.file_of(root).unwrap());
        let mut lowerer = Lowerer::new(ast, pool.checker(), &files, library, &modules, covering);
        work(&mut lowerer, rendered, names)
    })
    .unwrap()
}

#[test]
fn a_question_asked_of_the_checker_starts_its_instantiation_count_afresh() {
    // The pin counts the instantiations of one expression's check against
    // its limit of five million and starts again at the next. The check
    // leaves the count where its last expression ended, so a question the
    // lowering asks afterwards starts it again; here the count is at the
    // limit, as after an expression that used it up.
    let source = "function f(\n  x: Readonly<Map<string, number[]>> | undefined,\n  y: Iterable<string>,\n  z: Set<number>,\n  w: Set<string>,\n): void {}\nfunction main(): number {\n  return 0;\n}\n";
    with_lowerer(source, &[], |lowerer, _, _| {
        let ast = lowerer.ast;
        let root = lowerer.modules.entry_root().unwrap();
        let function = root.statements(ast).iter().next().unwrap();
        let types: Vec<TypeId> = function
            .parameters(ast)
            .iter()
            .map(|parameter| {
                let symbol = lowerer.checker.get_symbol_of_declaration(parameter);
                lowerer.checker.get_type_of_symbol(symbol)
            })
            .collect();
        // The members of a mapped type are instantiated when asked for.
        lowerer.checker.instantiation_count = 5_000_000;
        let Ok(Some(Type::Union(members))) = lowerer.lower_type(types[0]) else {
            panic!("a lowered union");
        };
        assert!(matches!(
            &members[..],
            [Type::Undefined, Type::Alias { .. }]
        ));
        // So are an instance's members, and the types a relation compares.
        let Ok(Some(iterable)) = lowerer.lower_type(types[1]) else {
            panic!("a lowered reference");
        };
        lowerer.checker.instantiation_count = 5_000_000;
        let test = lowerer.interface_test(&iterable).ok().flatten().unwrap();
        let Some(Type::Function { ret, .. }) = test.members.get("iterator").map(|field| &field.ty)
        else {
            panic!("the member `iterator`");
        };
        assert!(
            matches!(&**ret, Type::InterfaceRef { args, .. } if args[..] == [Type::String]),
            "{ret:?}"
        );
        assert!(
            test.non_shape_carriers
                .contains(&submilli_front_end::InterfaceCarrier::String)
        );
        // A relation compares the members of two instances, which it
        // instantiates: out of its count it would take each for `any`.
        lowerer.checker.instantiation_count = 5_000_000;
        assert_eq!(lowerer.is_related(types[2], types[1]), false);
        lowerer.checker.instantiation_count = 5_000_000;
        assert_eq!(lowerer.is_related(types[3], types[1]), true);
    });
}

/// The types of the internal file that have no lowering: what the pin's
/// checker needs in the global scope and no program may name (STC0027),
/// or a type that stays generic. None is a type of the prelude, of a
/// host package or of the standard library.
const INTERNAL_ONLY: [&str; 10] = [
    // Symbols (row `symbols`).
    "submilli.internal.d.ts:__submilli_function: unique symbol",
    "submilli.internal.d.ts:__submilli_index: unique symbol",
    "submilli.internal.d.ts:SymbolConstructor.iterator: unique symbol",
    "submilli.internal.d.ts:Symbol: SymbolConstructor",
    // The checker's intrinsic aliases have no body.
    "submilli.internal.d.ts:Uppercase: intrinsic",
    "submilli.internal.d.ts:Lowercase: intrinsic",
    "submilli.internal.d.ts:Capitalize: intrinsic",
    "submilli.internal.d.ts:Uncapitalize: intrinsic",
    "submilli.internal.d.ts:NoInfer: intrinsic",
    // A class's constructor, as a value (row `class-values`).
    "submilli.internal.d.ts:__submilli_parent_0: typeof Error",
];

/// The types whose lowering is not the type their declaration holds
/// (compared without the labels of aliases, [`plain`]).
const NOT_AS_DECLARED: [&str; 11] = [
    // (The parameter of `Object.entries` and `values`, SUB-2899: the mark
    // `string_keyof_includes_number` of the array-like member's signature, which
    // the lowering sets as upstream's front end does of a written one, and the
    // runtime's own declaration does not. Only `keyof` reads it.)
    "submilli.globals.d.ts:ObjectConstructor.entries(0): { readonly [key: string]: T } | { readonly length: number; readonly [key: number]: T } / { readonly [key: string]: T } | { readonly length: number; readonly [key: number]: T }",
    "submilli.globals.d.ts:ObjectConstructor.values(0): { readonly [key: string]: T } | { readonly length: number; readonly [key: number]: T } / { readonly [key: string]: T } | { readonly length: number; readonly [key: number]: T }",
    // `Question`, `Answer` and `AnswerValue`, aliases of unions of
    // interfaces, and
    // `Completion<T>`, an alias of a union of interfaces, which the
    // declaration names by a reference to the alias (`AliasRef`) and the
    // lowering writes out under the alias's label: the union the alias
    // stands for.
    "package.008.submilli-human.d.ts:submilli:human.Answers.answers: AnswerValue[] / AnswerValue[]",
    // (`DismissParamValue`, an alias of a union, SUB-2700.)
    "package.008.submilli-human.d.ts:submilli:human.DismissCondition.params: { [key: string]: DismissParamValue } / { [key: string]: DismissParamValue }",
    "package.008.submilli-human.d.ts:submilli:human.ask(0): Question / Question",
    "package.008.submilli-human.d.ts:submilli:human.ask(): Answer / Answer",
    // (Of `ask`'s overload, `ask(questions: readonly Question[])`, INT-091.)
    "package.008.submilli-human.d.ts:submilli:human.ask(0): readonly Question[] / readonly Question[]",
    "package.009.submilli-llm.d.ts:submilli:llm.batch(): Completion<T>[] / Completion<T>[]",
    "package.009.submilli-llm.d.ts:submilli:llm.call(): Completion<T> / Completion<T>",
    "package.009.submilli-llm.d.ts:submilli:llm.text(): Completion<string> / Completion<string>",
    "package.009.submilli-llm.d.ts:submilli:llm.texts(): Completion<string>[] / Completion<string>[]",
];

#[test]
fn every_type_of_the_runtimes_declarations_lowers() {
    // Every type the rendered declarations of the prelude, the host
    // packages and the standard library hold (a value's, each parameter
    // and result of a function, of a method and of a call signature, each
    // property, each alias's body) lowers, with the declaration's own
    // type parameters by their names; and but for the eleven listed it
    // lowers to the type the declaration holds.
    let sweep = sweep(&[]);
    assert_eq!(sweep.unexpressed, INTERNAL_ONLY);
    assert_eq!(sweep.different, NOT_AS_DECLARED);
    assert!(sweep.lowered >= 1400, "{}", sweep.lowered);
    assert!(sweep.compared >= 1250, "{}", sweep.compared);
}

#[test]
fn an_object_type_of_no_checker_type_keeps_its_shape_test() {
    // An object type the lowering builds itself (a literal's or a rest's
    // layout) was lowered from no checker type (INT-142, I-673): nothing
    // can be asked of what is assignable to it, so it has no carrier and
    // its test is the shape's (`None`); the same object type lowered from
    // the checker's `{ length: number }` has its carriers.
    let source =
        "function f(x: { length: number }): void {}\nfunction main(): number {\n  return 0;\n}\n";
    let field = |ty: Type| submilli_front_end::types::ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    };
    with_lowerer(source, &[], |lowerer, _, _| {
        let layout = Type::Object {
            fields: [("size".to_string(), field(Type::Number))].into(),
            index: None,
            more_indexes: Vec::new(),
        };
        assert!(matches!(lowerer.interface_test(&layout), Ok(None)));
        let ast = lowerer.ast;
        let root = lowerer.modules.entry_root().unwrap();
        let function = root.statements(ast).iter().next().unwrap();
        let parameter = function.parameters(ast).iter().next().unwrap();
        let symbol = lowerer.checker.get_symbol_of_declaration(parameter);
        let ty = lowerer.checker.get_type_of_symbol(symbol);
        let Ok(Some(object)) = lowerer.lower_type(ty) else {
            panic!("a lowered object type");
        };
        let test = lowerer.interface_test(&object).ok().flatten().unwrap();
        assert!(
            test.non_shape_carriers
                .contains(&submilli_front_end::InterfaceCarrier::String)
        );
    });
}

#[test]
fn an_intersection_with_an_object_literals_type_does_not_decide_the_object_types_test() {
    // An intersection one of whose members is an object literal's type is
    // no instance of the object type it lowers to (INT-142's rust review,
    // round 3): TypeScript relates to the literal's type only what has no
    // property it lacks, so a string, which the written `{ length: number }`
    // admits, would be missing from the object type's carriers were the
    // intersection lowered first.
    let source = "function f(x: { length: number }): void {}\nconst v = { length: 0 };\nfunction main(): number {\n  return 0;\n}\n";
    with_lowerer(source, &[], |lowerer, _, _| {
        let ast = lowerer.ast;
        let root = lowerer.modules.entry_root().unwrap();
        let statements = root.statements(ast);
        let mut statements = statements.iter();
        let function = statements.next().unwrap();
        let parameter = function.parameters(ast).iter().next().unwrap();
        let symbol = lowerer.checker.get_symbol_of_declaration(parameter);
        let written = lowerer.checker.get_type_of_symbol(symbol);
        let variable = statements.next().unwrap();
        let declaration = variable
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .iter()
            .next()
            .unwrap();
        let literal = lowerer
            .checker
            .get_type_of_expression(declaration.initializer(ast));
        let intersection = lowerer.checker.get_intersection_type(&[literal, written]);
        assert!(
            lowerer
                .checker
                .ty(literal)
                .object_flags
                .intersects(crate::prelude::ObjectFlags::OBJECT_LITERAL)
        );
        let Ok(Some(first)) = lowerer.lower_type(intersection) else {
            panic!("a lowered intersection");
        };
        let Ok(Some(object)) = lowerer.lower_type(written) else {
            panic!("a lowered object type");
        };
        assert_eq!(first, object);
        let test = lowerer.interface_test(&object).ok().flatten().unwrap();
        assert!(
            test.non_shape_carriers
                .contains(&submilli_front_end::InterfaceCarrier::String)
        );
    });
}
