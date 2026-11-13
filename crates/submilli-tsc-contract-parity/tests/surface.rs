//! Every public method of the carried types behaves as upstream's (D-090):
//! run on upstream's own values (the typed ASTs, types and diagnostics of its
//! fixture programs, the runtime's declarations), ours and upstream's give
//! results that print the same.

mod common;

use common::{FIXTURES, files_under, on_big_stack, show_all};
use submilli_tsc_contract_parity::{Mirror, ours, up};

/// Both results print the same (`Debug`).
macro_rules! same {
    ($label:expr, $ours:expr, $up:expr) => {{
        let ours = format!("{:?}", $ours);
        let up = format!("{:?}", $up);
        assert!(
            ours == up,
            "{}: {}:\nours:     {}\nupstream: {}",
            $label,
            stringify!($ours),
            &ours[..ours.len().min(600)],
            &up[..up.len().min(600)]
        );
    }};
}

fn rendered(result: Result<ours::rendering::RenderedText, ours::rendering::RenderError>) -> String {
    format!("{:?}", result.map_err(|error| error.to_string()))
}

fn rendered_up(result: Result<up::rendering::RenderedText, up::rendering::RenderError>) -> String {
    format!("{:?}", result.map_err(|error| error.to_string()))
}

/// The methods of `Type` and the free functions over types.
fn types_behave(label: &str, o: &ours::Type, u: &up::Type) {
    same!(label, o.to_string(), u.to_string());
    for limits in [
        ours::rendering::RenderLimits::default(),
        ours::rendering::RenderLimits {
            bytes: 40,
            steps: 8,
            type_depth: 3,
        },
    ] {
        same!(
            label,
            rendered(o.render_checked(limits)),
            rendered_up(u.render_checked(limits.to_upstream()))
        );
    }
    same!(label, o.is_regexp_match_array(), u.is_regexp_match_array());
    same!(label, o.is_structural_object(), u.is_structural_object());
    same!(label, o.without_enum_member(), u.without_enum_member());
    same!(label, o.is_literal_type(), u.is_literal_type());
    same!(label, o.is_enum_member(), u.is_enum_member());
    same!(label, o.enum_member_name(), u.enum_member_name());
    same!(label, o.enum_member_value(), u.enum_member_value());
    same!(label, o.without_aliases(), u.without_aliases());
    same!(label, o.holds_every_value(), u.holds_every_value());
    same!(label, o.holds_undefined(), u.holds_undefined());
    same!(
        label,
        o.has_type_parameter_member(),
        u.has_type_parameter_member()
    );
    same!(label, o.names_undefined(), u.names_undefined());
    same!(label, o.indexes_by_name(), u.indexes_by_name());
    same!(label, o.lowers_to_erased_slot(), u.lowers_to_erased_slot());
    same!(
        label,
        o.is_utility_application(),
        u.is_utility_application()
    );
    same!(label, o.is_type_operator(), u.is_type_operator());
    same!(
        label,
        o.unboxed_union_primitive(),
        u.unboxed_union_primitive()
    );
    same!(label, o.is_boxed_union(), u.is_boxed_union());
    if let (
        ours::Type::Object {
            index,
            more_indexes,
            ..
        },
        up::Type::Object {
            index: index_up,
            more_indexes: more_up,
            ..
        },
    ) = (o, u)
    {
        let stored: Vec<_> = ours::stored_index_signatures(index, more_indexes).collect();
        let stored_up: Vec<_> = up::stored_index_signatures(index_up, more_up).collect();
        same!(label, stored, stored_up);
        for (signature, signature_up) in stored.iter().zip(&stored_up) {
            same!(label, signature.is_string(), signature_up.is_string());
        }
        same!(
            label,
            ours::split_index_signatures(stored.into_iter().cloned().rev().collect()),
            up::split_index_signatures(stored_up.into_iter().cloned().rev().collect())
        );
    }
    same!(
        label,
        ours::Type::indexed_access(o.clone(), ours::Type::String),
        up::Type::indexed_access(u.clone(), up::Type::String)
    );
    same!(label, o.refinement_pieces(), u.refinement_pieces());
    same!(
        label,
        o.refines_type_parameter(),
        u.refines_type_parameter()
    );
    same!(label, o.peel(), u.peel());
    same!(label, o.is_empty_object(), u.is_empty_object());
    same!(label, o.lowered(), u.lowered());
    same!(
        label,
        o.peel_preserving_readonly(),
        u.peel_preserving_readonly()
    );
    same!(label, o.is_readonly_array(), u.is_readonly_array());
    same!(label, o.rest_element(), u.rest_element());
    same!(
        label,
        o.rest_array_ignoring_readonly(),
        u.rest_array_ignoring_readonly()
    );
    same!(label, o.holds_no_element(), u.holds_no_element());
    same!(label, o.is_array_like_union(), u.is_array_like_union());
    same!(
        label,
        o.array_like_union_element(),
        u.array_like_union_element()
    );
    same!(
        label,
        o.string_or_array_union_arrays(),
        u.string_or_array_union_arrays()
    );
    same!(label, o.array_like_union_view(), u.array_like_union_view());
    same!(label, o.is_void(), u.is_void());
    same!(label, o.carries_void(), u.carries_void());
    same!(label, o.primitive_behavior(), u.primitive_behavior());
    same!(label, o.is_bigint(), u.is_bigint());
    same!(label, o.widen_literal(), u.widen_literal());
    same!(label, o.literal_base(), u.literal_base());
    same!(label, o.is_string_shaped(), u.is_string_shaped());
    same!(label, o.contains_string(), u.contains_string());
    same!(
        label,
        o.any_member(&|t| t.is_void()),
        u.any_member(&|t| t.is_void())
    );
    same!(
        label,
        o.all_members(&|t| t.is_literal_type()),
        u.all_members(&|t| t.is_literal_type())
    );
    same!(label, o.spells_null(), u.spells_null());
    same!(label, o.spells_undefined(), u.spells_undefined());
    same!(
        label,
        ours::Type::stringifies_to_undefined(o),
        up::Type::stringifies_to_undefined(u)
    );
    same!(label, o.interface_routing(), u.interface_routing());
    same!(
        label,
        o.with_enum_member("A", ours::types::EnumValue::String("a".into()), 2),
        u.with_enum_member("A", up::types::EnumValue::String("a".into()), 2)
    );
    same!(label, ours::Shape::from_type(o), up::Shape::from_type(u));
    if let (Some(shape), Some(shape_up)) = (ours::Shape::from_type(o), up::Shape::from_type(u)) {
        same!(
            label,
            shape.canonical_display(),
            shape_up.canonical_display()
        );
        same!(label, shape.to_string(), shape_up.to_string());
    }
    same!(
        label,
        ours::typechecker::infer::narrowing::cast_info_for(ours::Type::Unknown, o.clone()),
        up::typechecker::infer::narrowing::cast_info_for(up::Type::Unknown, u.clone())
    );
    same!(
        label,
        ours::typechecker::infer::narrowing::LiteralValue::of_enum_member(o),
        up::typechecker::infer::narrowing::LiteralValue::of_enum_member(u)
    );
    let mut children = Vec::new();
    ours::type_size::for_each_child(o, |child| children.push(child.clone()));
    let mut children_up = Vec::new();
    up::type_size::for_each_child(u, |child| children_up.push(child.clone()));
    same!(label, children, children_up);
    same!(
        label,
        ours::type_size::map_children_infallible(o, |child| child.widen_literal()),
        up::type_size::map_children_infallible(u, |child| child.widen_literal())
    );
    let limits = ours::type_size::TypeLimits::default();
    let limits_up = up::type_size::TypeLimits::default();
    let mut budget = limits.budget();
    let mut budget_up = limits_up.budget();
    same!(label, budget.charge_copy(o, 3), budget_up.charge_copy(u, 3));
    same!(label, budget.charge(600), budget_up.charge(600));
    same!(label, limits.spend_work(10), limits_up.spend_work(10));
    same!(label, limits.limit_reached(), limits_up.limit_reached());
    same!(label, limits.take(), limits_up.take());
    same!(label, format!("{limits:?}"), format!("{limits_up:?}"));
}

/// Unions and the other functions of several types.
fn sets_behave(label: &str, types: &[ours::Type], types_up: &[up::Type]) {
    for (pair, pair_up) in types.windows(2).zip(types_up.windows(2)).take(200) {
        same!(
            label,
            ours::Type::union(pair.to_vec()),
            up::Type::union(pair_up.to_vec())
        );
        let mut with = pair.to_vec();
        with.extend([
            ours::Type::Undefined,
            ours::Type::empty_object(),
            ours::Type::BooleanLiteral(true),
            ours::Type::BooleanLiteral(false),
        ]);
        let mut with_up = pair_up.to_vec();
        with_up.extend([
            up::Type::Undefined,
            up::Type::empty_object(),
            up::Type::BooleanLiteral(true),
            up::Type::BooleanLiteral(false),
        ]);
        same!(
            label,
            ours::Type::union(with.clone()),
            up::Type::union(with_up.clone())
        );
        same!(
            label,
            ours::types::without_members_of_empty_object(with.clone()),
            up::types::without_members_of_empty_object(with_up.clone())
        );
        same!(
            label,
            ours::types::union_display_order(&with),
            up::types::union_display_order(&with_up)
        );
        same!(
            label,
            ours::Type::tuple(with.clone()),
            up::Type::tuple(with_up.clone())
        );
        same!(
            label,
            ours::Type::intersection(pair.to_vec()),
            up::Type::intersection(pair_up.to_vec())
        );
        same!(
            label,
            ours::Type::intersection(with.clone()),
            up::Type::intersection(with_up.clone())
        );
    }
}

/// The methods of a typed AST and of the nodes in it.
fn typed_ast_behaves(label: &str, o: &ours::TypedAst, u: &up::TypedAst) {
    same!(label, o.class_body_roots(), u.class_body_roots());
    same!(
        label,
        o.class_field_initializers(),
        u.class_field_initializers()
    );
    for key in u.authored_arguments.keys() {
        let span = ours::Span {
            file: ours::FileId(key.0),
            start: key.1,
            end: key.2,
        };
        same!(
            label,
            o.authored_call_arguments(span),
            u.authored_call_arguments(span.to_upstream())
        );
    }
    for (id, id_up) in o.expr_ids().unwrap().zip(u.expr_ids().unwrap()) {
        same!(label, o.source_type(id), u.source_type(id_up));
        same!(label, o.written_type(id), u.written_type(id_up));
        let (expr, expr_up) = (o.try_expr(id).unwrap(), u.try_expr(id_up).unwrap());
        same!(
            label,
            o.written_binding_type(expr.span, &expr.ty),
            u.written_binding_type(expr_up.span, &expr_up.ty)
        );
        same!(label, o.is_effect_free(id), u.is_effect_free(id_up));
        match (&expr.kind, &expr_up.kind) {
            (
                ours::TypedExprKind::OptionalChain { parts, .. },
                up::TypedExprKind::OptionalChain {
                    parts: parts_up, ..
                },
            ) => {
                for (part, part_up) in parts.iter().zip(parts_up) {
                    same!(label, part.result_ty(), part_up.result_ty());
                    same!(label, part.span(), part_up.span());
                    same!(label, part.is_optional(), part_up.is_optional());
                    let (mut part, mut part_up) = (part.clone(), part_up.clone());
                    part.set_result_ty(ours::Type::Never);
                    part_up.set_result_ty(up::Type::Never);
                    same!(label, part, part_up);
                }
            }
            (
                ours::TypedExprKind::ObjectLiteral { members, fields },
                up::TypedExprKind::ObjectLiteral {
                    members: members_up,
                    fields: fields_up,
                },
            ) => {
                for (member, member_up) in members.iter().zip(members_up) {
                    same!(
                        label,
                        member.expressions().collect::<Vec<_>>(),
                        member_up.expressions().collect::<Vec<_>>()
                    );
                    same!(label, member.expr_id(), member_up.expr_id());
                }
                for (field, field_up) in fields.iter().zip(fields_up) {
                    same!(
                        label,
                        field.source.literal_expr_id(),
                        field_up.source.literal_expr_id()
                    );
                }
                same!(
                    label,
                    ours::typed_ast::object_literal_layout(&expr.ty, fields),
                    up::typed_ast::object_literal_layout(&expr_up.ty, fields_up)
                );
            }
            (
                ours::TypedExprKind::ArrayLiteral { elements, .. },
                up::TypedExprKind::ArrayLiteral {
                    elements: elements_up,
                    ..
                },
            ) => {
                for (element, element_up) in elements.iter().zip(elements_up) {
                    same!(label, element.expr_id(), element_up.expr_id());
                }
            }
            _ => {}
        }
    }
    for (id, id_up) in o.stmt_ids().unwrap().zip(u.stmt_ids().unwrap()) {
        if let (
            ours::TypedStmtKind::Switch { cases, .. },
            up::TypedStmtKind::Switch {
                cases: cases_up, ..
            },
        ) = (
            &o.try_stmt(id).unwrap().kind,
            &u.try_stmt(id_up).unwrap().kind,
        ) {
            for (case, case_up) in cases.iter().zip(cases_up) {
                same!(
                    label,
                    case.label_comparisons().collect::<Vec<_>>(),
                    case_up.label_comparisons().collect::<Vec<_>>()
                );
            }
        }
    }
    for (decl, decl_up) in o.types.iter().zip(&u.types) {
        if let (ours::TypedTypeDecl::Class(class), up::TypedTypeDecl::Class(class_up)) =
            (decl, decl_up)
        {
            same!(
                label,
                class.effective_ctor_params(),
                class_up.effective_ctor_params()
            );
            for (accessor, accessor_up) in class.accessors.iter().zip(&class_up.accessors) {
                same!(label, accessor.name(), accessor_up.name());
                same!(label, accessor.body(), accessor_up.body());
                same!(label, accessor.visibility(), accessor_up.visibility());
            }
        }
    }
    for (span, span_up) in o.widened_bindings.iter().zip(&u.widened_bindings) {
        let ty = ours::Type::union(vec![ours::Type::Number, ours::Type::Undefined]);
        let ty_up = up::Type::union(vec![up::Type::Number, up::Type::Undefined]);
        same!(
            label,
            o.written_binding_type(*span, &ty),
            u.written_binding_type(*span_up, &ty_up)
        );
    }
    let (mut recorded, mut recorded_up) = (o.clone(), u.clone());
    recorded.record_authored_arguments(
        ours::Span::at(ours::FileId(9)),
        vec![ours::TypedArrayElement::Value(ours::ExprId(0))],
    );
    recorded_up.record_authored_arguments(
        up::Span::at(up::FileId(9)),
        vec![up::TypedArrayElement::Value(up::ExprId(0))],
    );
    same!(
        label,
        recorded.authored_arguments,
        recorded_up.authored_arguments
    );

    let declaration = ours::PackageDeclaration::from_typed_ast(o);
    let declaration_up = up::PackageDeclaration::from_typed_ast(u);
    same!(label, declaration, declaration_up);
    declarations_behave(label, &declaration, &declaration_up);
    let shapes: Vec<ours::Type> = o
        .expr_ids()
        .unwrap()
        .map(|id| o.try_expr(id).unwrap().ty.clone())
        .collect();
    let shapes_up: Vec<up::Type> = u
        .expr_ids()
        .unwrap()
        .map(|id| u.try_expr(id).unwrap().ty.clone())
        .collect();
    let table = ours::TypeInfoTable::collect("@acme/a", o);
    let table_up = up::TypeInfoTable::collect("@acme/a", u);
    same!(label, table, table_up);
    let (indexed, index) = ours::TypeInfoTable::collect_indexed("@acme/a", &o.shapes, &shapes);
    let (indexed_up, index_up) =
        up::TypeInfoTable::collect_indexed("@acme/a", &u.shapes, &shapes_up);
    same!(label, indexed, indexed_up);
    same!(label, index, index_up);
    same!(label, indexed.is_empty(), indexed_up.is_empty());
    for (ty, ty_up) in shapes.iter().zip(&shapes_up).take(300) {
        same!(label, indexed.type_id(ty), indexed_up.type_id(ty_up));
        same!(
            label,
            indexed.object_type_id(ty),
            indexed_up.object_type_id(ty_up)
        );
        same!(
            label,
            index.object_type_id(&indexed, ty),
            index_up.object_type_id(&indexed_up, ty_up)
        );
        same!(
            label,
            indexed.supports_host_json_type(ty),
            indexed_up.supports_host_json_type(ty_up)
        );
        same!(
            label,
            indexed.supports_host_json_object(ty),
            indexed_up.supports_host_json_object(ty_up)
        );
    }
    for info in &indexed.types {
        same!(
            label,
            indexed.get(info.id).map(|info| info.id.as_u32()),
            indexed_up
                .get(info.id.to_upstream())
                .map(|info| info.id.as_u32())
        );
        same!(label, info.id.as_usize(), info.id.to_upstream().as_usize());
    }
}

/// The methods of a declaration and of its parts.
fn declarations_behave(label: &str, o: &ours::PackageDeclaration, u: &up::PackageDeclaration) {
    same!(label, o.collect_shapes(), u.collect_shapes());
    let (mut refreshed, mut refreshed_up) = (o.clone(), u.clone());
    refreshed.refresh_shapes();
    refreshed_up.refresh_shapes();
    same!(label, refreshed, refreshed_up);
    same!(label, o.check_type_limits(), u.check_type_limits());
    for (symbol, symbol_up) in o.types.values().zip(u.types.values()) {
        same!(
            label,
            o.type_symbol(&symbol.mangled_name),
            u.type_symbol(&symbol_up.mangled_name)
        );
        if let (
            ours::TypeKind::Class {
                accessors, extends, ..
            },
            up::TypeKind::Class {
                accessors: accessors_up,
                extends: extends_up,
                ..
            },
        ) = (&symbol.kind, &symbol_up.kind)
        {
            for (accessor, accessor_up) in accessors.iter().zip(accessors_up) {
                same!(label, accessor.name(), accessor_up.name());
            }
            if let (Some(extends), Some(extends_up)) = (extends, extends_up) {
                same!(
                    label,
                    ours::ClassExtends::plain(extends.parent.clone()),
                    up::ClassExtends::plain(extends_up.parent.clone())
                );
            }
        }
    }
    for (value, value_up) in o.values.values().zip(u.values.values()) {
        if let (
            ours::ValueKind::Function { params, .. },
            up::ValueKind::Function {
                params: params_up, ..
            },
        ) = (&value.kind, &value_up.kind)
        {
            for (param, param_up) in params.iter().zip(params_up) {
                same!(label, param.is_omittable(), param_up.is_omittable());
                if let (Some(default), Some(default_up)) = (&param.default, &param_up.default) {
                    same!(
                        label,
                        default.replaces_undefined(),
                        default_up.replaces_undefined()
                    );
                }
                same!(
                    label,
                    ours::Param::new("p", param.ty.clone()),
                    up::Param::new("p", param_up.ty.clone())
                );
                same!(
                    label,
                    ours::Param::optional("p", param.ty.clone()),
                    up::Param::optional("p", param_up.ty.clone())
                );
                same!(
                    label,
                    ours::Param::rest("p", param.ty.clone()),
                    up::Param::rest("p", param_up.ty.clone())
                );
                same!(
                    label,
                    ours::Param::anon(param.ty.clone()),
                    up::Param::anon(param_up.ty.clone())
                );
                same!(
                    label,
                    ours::Param::with_default("p", param.ty.clone(), ours::DefaultValue::Undefined),
                    up::Param::with_default("p", param_up.ty.clone(), up::DefaultValue::Undefined)
                );
            }
        }
    }
    let mut bindings = std::collections::BTreeSet::new();
    o.collect_static_value_bindings(&mut bindings);
    let mut bindings_up = std::collections::BTreeSet::new();
    u.collect_static_value_bindings(&mut bindings_up);
    same!(label, bindings, bindings_up);
    for (symbol, symbol_up) in o.types.values().zip(u.types.values()) {
        let reference = ours::Type::interface_ref(
            ours::Package::prelude(),
            &symbol.name,
            symbol.mangled_name.clone(),
            Vec::new(),
        );
        let reference_up = up::Type::interface_ref(
            up::Package::prelude(),
            &symbol_up.name,
            symbol_up.mangled_name.clone(),
            Vec::new(),
        );
        same!(
            label,
            o.static_interface_of(&reference).map(|symbol| &symbol.name),
            u.static_interface_of(&reference_up)
                .map(|symbol| &symbol.name)
        );
        if let (
            ours::TypeKind::Interface { methods, .. },
            up::TypeKind::Interface {
                methods: methods_up,
                ..
            },
        ) = (&symbol.kind, &symbol_up.kind)
        {
            for (method, method_up) in methods.values().zip(methods_up.values()) {
                same!(
                    label,
                    method.signatures().collect::<Vec<_>>(),
                    method_up.signatures().collect::<Vec<_>>()
                );
            }
        }
    }
    if let (Some(dispatch), Some(dispatch_up)) = (&o.virtual_dispatch, &u.virtual_dispatch) {
        same!(label, dispatch.package_name(), dispatch_up.package_name());
        same!(label, dispatch.host_module(), dispatch_up.host_module());
    }
}

/// The fixture programs' typed ASTs and types, and their sources.
fn fixtures() -> Vec<(String, String)> {
    let files = files_under(FIXTURES);
    let paths: Vec<String> = files
        .into_iter()
        .filter(|path| path.ends_with(".ts"))
        .collect();
    let sources = show_all(&paths);
    paths.into_iter().zip(sources).collect()
}

#[test]
fn types_typed_asts_and_their_declarations_behave_as_upstreams() {
    let mut checked = 0;
    for (path, source) in fixtures() {
        on_big_stack(|| {
            let (typed_ast_up, _) = up::typecheck_to_typed_ast(&source, up::FileId(0));
            let typed_ast = ours::TypedAst::from_upstream(typed_ast_up.clone());
            typed_ast_behaves(&path, &typed_ast, &typed_ast_up);
            let types_up: Vec<up::Type> = typed_ast_up
                .expr_ids()
                .unwrap()
                .map(|id| typed_ast_up.try_expr(id).unwrap().ty.clone())
                .collect();
            let types: Vec<ours::Type> = types_up
                .iter()
                .cloned()
                .map(Mirror::from_upstream)
                .collect();
            for (ty, ty_up) in types.iter().zip(&types_up) {
                types_behave(&path, ty, ty_up);
            }
            sets_behave(&path, &types, &types_up);
        });
        checked += 1;
    }
    assert!(checked > 1000, "only {checked} fixtures");
}

#[test]
fn the_runtimes_declarations_behave_as_upstreams() {
    let (prelude, host, internal) = up::runtime::prelude::cached_runtime_package_declarations();
    let stdlib = up::runtime::stdlib_package_declarations();
    for declaration_up in prelude.iter().chain(host).chain(internal).chain(&stdlib) {
        let label = declaration_up.package_name.clone();
        on_big_stack(|| {
            let declaration = ours::PackageDeclaration::from_upstream(declaration_up.clone());
            declarations_behave(&label, &declaration, declaration_up);
            let mut types = Vec::new();
            let mut types_up = Vec::new();
            for (symbol, symbol_up) in declaration
                .types
                .values()
                .zip(declaration_up.types.values())
            {
                if let (
                    ours::TypeKind::Interface { properties, .. },
                    up::TypeKind::Interface {
                        properties: properties_up,
                        ..
                    },
                ) = (&symbol.kind, &symbol_up.kind)
                {
                    for (property, property_up) in properties.values().zip(properties_up.values()) {
                        types.push(property.ty.clone());
                        types_up.push(property_up.ty.clone());
                    }
                }
            }
            for (ty, ty_up) in types.iter().zip(&types_up) {
                types_behave(&label, ty, ty_up);
            }
            sets_behave(&label, &types, &types_up);
        });
    }
}

#[test]
fn doc_comments_parse_as_upstreams() {
    let mut parsed = 0;
    for (path, source) in fixtures() {
        let mut from = 0;
        while let Some(start) = source[from..].find("/**").map(|at| at + from) {
            let Some(end) = source[start..].find("*/").map(|at| at + start + 2) else {
                break;
            };
            let text = &source[start..end];
            let span = ours::Span {
                file: ours::FileId(0),
                start: start as u32,
                end: end as u32,
            };
            let raw = ours::RawDoc {
                text: text.to_string(),
                span,
            };
            let raw_up = up::RawDoc {
                text: text.to_string(),
                span: span.to_upstream(),
            };
            same!(
                &path,
                ours::parse_doc_comment(&raw).map_err(|e| e.to_string()),
                up::parse_doc_comment(&raw_up).map_err(|e| e.to_string())
            );
            same!(
                &path,
                ours::doc(ours::FileId::PRELUDE, text),
                up::doc(up::FileId::PRELUDE, text)
            );
            parsed += 1;
            from = end;
        }
    }
    for text in [
        "/** Reads it.\n * @param path where\n * @returns the text\n * @throws Error when missing\n * @deprecated use `open`\n * @example read(\"a\")\n * @custom tag body\n */",
        "/**\n * @capability fs:read { path: path, mode: \"r\", depth: -1.5, deep: options.inner.path, ok: true, none: null } - reads\n * @capability  { broken\n * @capability net:fetch {: , url: }\n */",
        "/** @param {string} name the name */",
        "/***/",
        "/** \u{FDD0} é \r\n * @param x\r * y */",
        "/** not closed",
    ] {
        let span = ours::Span {
            file: ours::FileId(3),
            start: 10,
            end: 10 + text.len() as u32,
        };
        let raw = ours::RawDoc {
            text: text.to_string(),
            span,
        };
        let raw_up = up::RawDoc {
            text: text.to_string(),
            span: span.to_upstream(),
        };
        same!(
            text,
            ours::parse_doc_comment(&raw).map_err(|e| e.to_string()),
            up::parse_doc_comment(&raw_up).map_err(|e| e.to_string())
        );
        same!(
            text,
            ours::doc(ours::FileId(3), text),
            up::doc(up::FileId(3), text)
        );
    }
    assert!(parsed > 20, "only {parsed} doc comments in the fixtures");
}

#[test]
fn diagnostics_render_as_upstreams() {
    let mut rendered_any = 0;
    for (path, source) in fixtures().into_iter().take(400) {
        on_big_stack(|| {
            let (_, diagnostics_up) = up::typecheck_to_typed_ast(&source, up::FileId(0));
            let diagnostics: Vec<ours::Diagnostic> = diagnostics_up.clone().into_ours();
            let (sources, _) = ours::Sources::single(path.as_str(), &source).unwrap();
            let (sources_up, _) = up::Sources::single(path.as_str(), &source).unwrap();
            for (diagnostic, diagnostic_up) in diagnostics.iter().zip(&diagnostics_up) {
                same!(
                    &path,
                    ours::diagnostics::render(diagnostic, &sources),
                    up::diagnostics::render(diagnostic_up, &sources_up)
                );
                let small = ours::rendering::RenderLimits {
                    bytes: 60,
                    steps: 5,
                    type_depth: 2,
                };
                same!(
                    &path,
                    rendered(ours::diagnostics::render_with_limits(
                        diagnostic, &sources, small
                    )),
                    rendered_up(up::diagnostics::render_with_limits(
                        diagnostic_up,
                        &sources_up,
                        small.to_upstream()
                    ))
                );
                rendered_any += 1;
            }
            same!(
                &path,
                rendered(ours::diagnostics::render_collection(&diagnostics, &sources)),
                rendered_up(up::diagnostics::render_collection(
                    &diagnostics_up,
                    &sources_up
                ))
            );
            same!(
                &path,
                ours::diagnostics::render_list(&diagnostics, &sources).map_err(|e| e.to_string()),
                up::diagnostics::render_list(&diagnostics_up, &sources_up)
                    .map_err(|e| e.to_string())
            );
        });
    }
    assert!(
        rendered_any > 50,
        "only {rendered_any} diagnostics rendered"
    );
    same!(
        "limits",
        ours::rendering::RenderLimits::collection(),
        up::rendering::RenderLimits::collection()
    );
    same!(
        "truncated",
        ours::rendering::TRUNCATED,
        up::rendering::TRUNCATED
    );
    let errors = || {
        [
            ours::rendering::RenderError::Allocation,
            ours::rendering::RenderError::Truncated,
            ours::rendering::RenderError::InvalidMetadata("m"),
        ]
    };
    for (error, again) in errors().into_iter().zip(errors()) {
        let error_up = again.to_upstream();
        same!(
            "failure",
            ours::rendering::failure_text("primary", &error),
            up::rendering::failure_text("primary", &error_up)
        );
    }
    for (text, bytes) in [
        ("short", 100),
        ("a longer text than the limit", 10),
        ("é\u{FDD0}x", 2),
    ] {
        same!(
            text,
            rendered(ours::rendering::bounded_text(text, bytes)),
            rendered_up(up::rendering::bounded_text(text, bytes))
        );
    }
}

#[test]
fn the_small_constructors_behave_as_upstreams() {
    same!("prelude", ours::Package::prelude(), up::Package::prelude());
    same!(
        "user",
        ours::Package::user().as_str(),
        up::Package::user().as_str()
    );
    let name = ours::mangle::prelude("E");
    let name_up = up::mangle::prelude("E");
    same!(
        "interface",
        ours::Type::interface_ref(
            ours::Package::prelude(),
            "Map",
            name.clone(),
            vec![ours::Type::Number]
        ),
        up::Type::interface_ref(
            up::Package::prelude(),
            "Map",
            name_up.clone(),
            vec![up::Type::Number]
        )
    );
    same!(
        "class",
        ours::Type::class_ref(ours::Package::user(), "C", name.clone(), Vec::new()),
        up::Type::class_ref(up::Package::user(), "C", name_up.clone(), Vec::new())
    );
    same!(
        "number enum",
        ours::Type::number_enum(ours::Package::user(), "E", name.clone()),
        up::Type::number_enum(up::Package::user(), "E", name_up.clone())
    );
    same!(
        "string enum",
        ours::Type::string_enum(ours::Package::user(), "E", name.clone()),
        up::Type::string_enum(up::Package::user(), "E", name_up.clone())
    );
    same!(
        "alias ref",
        ours::Type::alias_ref(ours::Package::user(), "A", name.clone(), Vec::new()),
        up::Type::alias_ref(up::Package::user(), "A", name_up.clone(), Vec::new())
    );
    same!(
        "alias",
        ours::Type::alias_ty(
            ours::Package::user(),
            "A",
            name.clone(),
            Vec::new(),
            Box::new(ours::Type::String)
        ),
        up::Type::alias_ty(
            up::Package::user(),
            "A",
            name_up.clone(),
            Vec::new(),
            Box::new(up::Type::String)
        )
    );
    same!(
        "prelude interface",
        ours::Type::prelude_interface("Set", vec![ours::Type::String]),
        up::Type::prelude_interface("Set", vec![up::Type::String])
    );
    same!(
        "error",
        ours::Type::prelude_error_class(),
        up::Type::prelude_error_class()
    );
    same!(
        "range error",
        ours::Type::prelude_range_error_class(),
        up::Type::prelude_range_error_class()
    );
    same!(
        "regexp",
        ours::Type::regexp_element(),
        up::Type::regexp_element()
    );
    same!(
        "any object",
        ours::Type::any_object(),
        up::Type::any_object()
    );
    for (actual, expected, rest) in [(0, 0, false), (1, 2, false), (3, 2, true), (2, 3, true)] {
        same!(
            "arity",
            ours::Type::function_arity_fits(actual, expected, rest),
            up::Type::function_arity_fits(actual, expected, rest)
        );
    }
    for digits in ["0", "-0", "00012", "-0034", "5"] {
        same!(
            digits,
            ours::types::bigint_literal_type(digits),
            up::types::bigint_literal_type(digits)
        );
        same!(
            digits,
            ours::types::negate_bigint_digits(digits),
            up::types::negate_bigint_digits(digits)
        );
    }
    same!(
        "member",
        ours::types::EnumMember::new("A", 1u32, 3),
        up::types::EnumMember::new("A", 1u32, 3)
    );
    same!(
        "literal",
        ours::types::EnumValue::Number(ours::types::LiteralF64(2.0)).literal_type(),
        up::types::EnumValue::Number(up::types::LiteralF64(2.0)).literal_type()
    );
    let field = ours::ObjectField::optional(ours::Type::String);
    let field_up = up::ObjectField::optional(up::Type::String);
    same!("field", field.read_ty(), field_up.read_ty());
    same!(
        "required",
        ours::ObjectField::required(ours::Type::Number),
        up::ObjectField::required(up::Type::Number)
    );
    same!(
        "widen",
        ours::ObjectField::widen_optional(true, ours::Type::Null),
        up::ObjectField::widen_optional(true, up::Type::Null)
    );
    let index = ours::IndexSignature {
        string_keyof_includes_number: false,
        key: Box::new(ours::Type::String),
        value: Box::new(ours::Type::Number),
        readonly: true,
    };
    let index_up = index.clone().to_upstream();
    same!("index", index.read_ty(), index_up.read_ty());
    let generics = ours::GenericParameters::unconstrained(vec!["T".into(), "U".into()]);
    let generics_up = up::GenericParameters::unconstrained(vec!["T".into(), "U".into()]);
    same!("generics", generics, generics_up);
    same!("generics deref", generics.len(), generics_up.len());
    same!("generics slice", &generics[..], &generics_up[..]);
    same!(
        "generics iter",
        (&generics).into_iter().collect::<Vec<_>>(),
        (&generics_up).into_iter().collect::<Vec<_>>()
    );
    same!(
        "generics default",
        ours::GenericParameters::default(),
        up::GenericParameters::default()
    );
    let constrained = ours::GenericParameters {
        names: vec!["K".into()],
        constraints: Box::new([("K".to_string(), ours::Type::String)].into()),
    };
    same!(
        "generics json",
        serde_json::to_string(&constrained).unwrap(),
        serde_json::to_string(&constrained.clone().to_upstream()).unwrap()
    );
    let spans = [
        ours::Span::at(ours::FileId(1)),
        ours::Span::new(ours::FileId(0), 4, 4).unwrap(),
        ours::Span::new(ours::FileId(0), 1, 3).unwrap(),
        ours::Span::new(ours::FileId(0), 1, 2).unwrap(),
    ];
    for left in spans {
        for right in spans {
            same!(
                "span order",
                left.cmp(&right),
                left.to_upstream().cmp(&right.to_upstream())
            );
            same!(
                "file order",
                left.file.partial_cmp(&right.file),
                left.file
                    .to_upstream()
                    .partial_cmp(&right.file.to_upstream())
            );
        }
    }
    same!(
        "maybe missing",
        ours::MaybeMissingLocal {
            message: "m".into(),
            has_present_flag: true
        },
        up::MaybeMissingLocal {
            message: "m".into(),
            has_present_flag: true
        }
    );
    same!(
        "index map",
        index.map_types(ours::Type::widen_literal),
        index_up.map_types(up::Type::widen_literal)
    );
    same!(
        "index try",
        index.try_map_types(|t| Ok::<_, ()>(t.clone())),
        index_up.try_map_types(|t| Ok::<_, ()>(t.clone()))
    );
    let tuple = ours::TupleType {
        elements: vec![ours::Type::Number, ours::Type::String],
        optional: 1,
    };
    let tuple_up = tuple.clone().to_upstream();
    same!("tuple", tuple.required_len(), tuple_up.required_len());
    same!(
        "tuple map",
        tuple.map(ours::Type::widen_literal),
        tuple_up.map(up::Type::widen_literal)
    );
    same!(
        "tuple try",
        tuple.try_map(|t| Ok::<_, ()>(t.clone())),
        tuple_up.try_map(|t| Ok::<_, ()>(t.clone()))
    );
    same!(
        "tuple from",
        ours::TupleType::from(vec![ours::Type::Null]),
        up::TupleType::from(vec![up::Type::Null])
    );
    same!("tuple deref", tuple.len(), tuple_up.len());
    same!(
        "tuple iter",
        (&tuple).into_iter().collect::<Vec<_>>(),
        (&tuple_up).into_iter().collect::<Vec<_>>()
    );
    same!(
        "tuple owned iter",
        tuple.clone().into_iter().collect::<Vec<_>>(),
        tuple_up.clone().into_iter().collect::<Vec<_>>()
    );
    for name in [
        "assert",
        "JSON.stringify",
        "JSON.parse",
        "BigInt.fromString",
        "toString",
        "toObject",
        "nope",
        "__submilli_assert",
    ] {
        same!(
            name,
            ours::Intrinsic::from_name(name),
            up::Intrinsic::from_name(name)
        );
    }
    for (intrinsic, intrinsic_up) in [
        (ours::Intrinsic::Assert, up::Intrinsic::Assert),
        (ours::Intrinsic::JsonStringify, up::Intrinsic::JsonStringify),
        (ours::Intrinsic::JsonParse, up::Intrinsic::JsonParse),
        (
            ours::Intrinsic::BigIntFromString,
            up::Intrinsic::BigIntFromString,
        ),
        (ours::Intrinsic::ToString, up::Intrinsic::ToString),
        (ours::Intrinsic::ToObject, up::Intrinsic::ToObject),
    ] {
        same!("intrinsic", intrinsic.params(), intrinsic_up.params());
        same!("intrinsic", intrinsic.ret(), intrinsic_up.ret());
        same!("intrinsic", intrinsic.name(), intrinsic_up.name());
        same!(
            "intrinsic",
            ours::Intrinsic::from_name(intrinsic.name()),
            up::Intrinsic::from_name(intrinsic_up.name())
        );
    }
    for dispatch in [
        ours::VirtualDispatch::Tools,
        ours::VirtualDispatch::Mcp {
            server: "github".into(),
        },
    ] {
        let dispatch_up = dispatch.clone().to_upstream();
        same!(
            "dispatch",
            dispatch.package_name(),
            dispatch_up.package_name()
        );
        same!(
            "dispatch",
            dispatch.host_module(),
            dispatch_up.host_module()
        );
    }
    use ours::typechecker::infer::narrowing as n;
    use up::typechecker::infer::narrowing as nu;
    let local = n::ReferencePath {
        root: n::BindingId::Local {
            name: "x".into(),
            decl_scope: n::ScopeId(1),
        },
        chain: vec![
            n::PathElem::Field("a".into()),
            n::PathElem::Index(n::LiteralValue::Number(ours::types::LiteralF64(1.0))),
        ],
    };
    let paths = [
        local.clone(),
        n::ReferencePath::root(n::BindingId::This),
        n::ReferencePath {
            root: n::BindingId::Global(ours::mangle::package_symbol("main", "g")),
            chain: vec![
                n::PathElem::Key(n::BindingId::This, n::KeyKind::Element),
                n::PathElem::Index(n::LiteralValue::String("k\"".into())),
                n::PathElem::Index(n::LiteralValue::BigInt("5".into())),
                n::PathElem::Index(n::LiteralValue::Null),
                n::PathElem::Index(n::LiteralValue::Undefined),
                n::PathElem::Index(n::LiteralValue::Boolean(true)),
            ],
        },
        n::ReferencePath::root(local.root.clone()),
    ];
    for path in &paths {
        let path_up: nu::ReferencePath = path.clone().to_upstream();
        same!("path", path.render(), path_up.render());
        same!("path", path.is_bare_local(), path_up.is_bare_local());
        same!("path", path.root.render(), path_up.root.render());
        for other in &paths {
            same!(
                "path",
                path.is_prefix_of(other),
                path_up.is_prefix_of(&other.clone().to_upstream())
            );
        }
    }
}

/// `Vec<Diagnostic>` from upstream's, by element.
trait FromUpstreamVec {
    fn into_ours(self) -> Vec<ours::Diagnostic>;
}

impl FromUpstreamVec for Vec<up::Diagnostic> {
    fn into_ours(self) -> Vec<ours::Diagnostic> {
        self.into_iter().map(Mirror::from_upstream).collect()
    }
}

/// Types of the variants and fields the re-pin to `b13b1727` brings
/// (CD-004, CD-012, CD-013, D-221), which upstream's fixtures may not
/// hold: each through every method as `types_behave` and `sets_behave`
/// run them, built in ours and converted.
#[test]
fn the_types_of_the_new_pin_behave_as_upstreams() {
    use ours::types::MappedModifier;
    let var = |name: &str| ours::Type::TypeVar(name.to_string());
    let signature = |key: ours::Type, value: ours::Type| ours::IndexSignature {
        string_keyof_includes_number: true,
        key: Box::new(key),
        value: Box::new(value),
        readonly: false,
    };
    let brand = ours::Type::Object {
        fields: [(
            "brand".to_string(),
            ours::ObjectField::required(ours::Type::StringLiteral("id".to_string())),
        )]
        .into(),
        index: None,
        more_indexes: Vec::new(),
    };
    let function = |ret: ours::Type| ours::Type::Function {
        params: vec![ours::Type::Number],
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    };
    let types = vec![
        ours::Type::Object {
            fields: Default::default(),
            index: Some(signature(ours::Type::String, ours::Type::Unknown)),
            more_indexes: vec![
                signature(ours::Type::Number, ours::Type::Number),
                signature(
                    ours::Type::TemplateLiteral {
                        parts: vec!["id-".to_string(), String::new()],
                        substitutions: vec![ours::Type::String],
                    },
                    ours::Type::Boolean,
                ),
            ],
        },
        ours::Type::Mapped {
            key: "K".to_string(),
            constraint: Box::new(ours::Type::KeyOf(Box::new(var("T")))),
            name: Some(Box::new(var("K"))),
            template: Box::new(ours::Type::indexed_access(var("T"), var("K"))),
            optional: MappedModifier::Add,
            readonly: MappedModifier::Remove,
        },
        ours::Type::Conditional {
            check: Box::new(var("T")),
            extends: Box::new(ours::Type::Array(Box::new(var("U")))),
            infers: vec!["U".to_string()],
            true_ty: Box::new(var("U")),
            false_ty: Box::new(function(ours::Type::Never)),
        },
        ours::Type::intersection(vec![ours::Type::String, brand.clone()]),
        ours::Type::intersection(vec![var("T"), var("U")]),
        ours::Type::intersection(vec![
            function(ours::Type::Number),
            function(ours::Type::String),
        ]),
        ours::Type::Array(Box::new(ours::Type::intersection(vec![var("T"), brand]))),
        ours::Type::Function {
            params: vec![ours::Type::Unknown],
            optional: 0,
            ret: Box::new(ours::Type::Void),
            predicate: Some(Box::new(ours::TypePredicate {
                parameter_index: 0,
                asserted_type: ours::Type::String,
                kind: ours::PredicateKind::Asserts,
            })),
            has_rest: false,
        },
    ];
    let types_up: Vec<up::Type> = types.iter().cloned().map(Mirror::to_upstream).collect();
    on_big_stack(move || {
        for (ty, ty_up) in types.iter().zip(&types_up) {
            types_behave("new pin", ty, ty_up);
            same!(
                "new pin",
                ours::type_size::check(ty),
                up::type_size::check(ty_up)
            );
        }
        sets_behave("new pin", &types, &types_up);
    });
    for kind in [
        ours::PredicateKind::Guard,
        ours::PredicateKind::Asserts,
        ours::PredicateKind::AssertsTruthy,
    ] {
        let kind_up = kind.to_upstream();
        same!("predicate", kind.is_guard(), kind_up.is_guard());
        same!("predicate", kind.is_assertion(), kind_up.is_assertion());
        same!("predicate", kind.return_type(), kind_up.return_type());
    }
    same!(
        "an intersection of fewer than two members",
        ours::type_size::check(&ours::Type::Intersection(vec![ours::Type::String])),
        up::type_size::check(&up::Type::Intersection(vec![up::Type::String]))
    );
    same!(
        "functions",
        ours::FileId::FUNCTIONS.reserved_path(),
        up::FileId::FUNCTIONS.reserved_path()
    );
    same!(
        "function argument",
        ours::mangle::function_argument("p", 2),
        up::mangle::function_argument("p", 2)
    );
    same!(
        "function invoke",
        ours::mangle::function_invoke("p"),
        up::mangle::function_invoke("p")
    );
    same!(
        "limits",
        (
            ours::compiler_limits::MAX_OPEN_INTERSECTIONS,
            ours::compiler_limits::MAX_FUNCTION_PARAMS
        ),
        (
            up::compiler_limits::MAX_OPEN_INTERSECTIONS,
            up::compiler_limits::MAX_FUNCTION_PARAMS
        )
    );
}
