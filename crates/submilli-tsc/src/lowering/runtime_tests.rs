//! The typed AST's `runtime_type_tests` (`docs/runtime-contract.md` §2.1):
//! for the type of every expression the lowering pushes, the test the back
//! end reads where it tests a value against the type, with the tests of
//! the types that type holds, as upstream's `record_runtime_type_test`
//! (`infer/classes.rs`) fills the table: an interface's
//! `InterfaceNarrowingTest` (`interfaces`), the type itself as a `Shape`
//! where the back end can test every value of it structurally
//! (`runtime_type_is_testable`, `typed_ast.rs`), and `Representation`
//! otherwise (a type parameter).
//!
//! The lowering produces no class, enum or alias type yet (INT-005), whose
//! tests need their declarations: an internal failure stands for one.
//! Upstream tests a type that another holds (an element, a member, a
//! parameter) in a second mode, where a reference to an interface or to a
//! recursive alias inside an array, tuple, union or object is testable too
//! (`field_runtime_type_is_testable`). No type the lowering produces holds
//! such a reference there (an interface's members are structural, a rest
//! parameter's elements too, `interfaces`, `calls`), so the two modes agree
//! and there is one; INT-005, which lowers arrays and unions of interfaces,
//! brings the second.

use submilli_tsc_contract::Type;
use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::compiler_limits::MAX_TYPE_DEPTH;
use submilli_tsc_contract::typed_ast::FieldNarrowingTest;

use super::script::{Lowerer, Step, Stop};
use super::types::copy_parts;

impl Lowerer<'_, '_> {
    /// Records the runtime test of `ty`, the type of an expression, and of
    /// the types it holds; once per type.
    pub(super) fn record_runtime_type_test(&mut self, ty: &Type) -> Step<()> {
        self.record_test(ty, 0)
    }

    fn record_test(&mut self, ty: &Type, depth: u32) -> Step<()> {
        // A defence: this recursion is as deep as a type of the tree, an
        // interface in it and a member of the interface are together
        // (`MAX_TEST_DEPTH`).
        if depth > MAX_TEST_DEPTH {
            return Err(internal("a runtime test nests deeper than a type can").into());
        }
        // The table's key is the type without its aliases and refinements
        // (upstream also erases the body form of a type parameter, which
        // the lowering never produces).
        let key = ty.peel();
        if self.typed_ast.runtime_type_tests.contains_key(key) {
            return Ok(());
        }
        // The key and the test are copies.
        self.charge_test(copy_parts(key).saturating_mul(2))?;
        // Upstream's placeholder, which ends the recursion of a type that
        // holds itself; the lowering's types hold none, so it is replaced
        // below before anything reads it.
        self.typed_ast
            .runtime_type_tests
            .insert(key.clone(), FieldNarrowingTest::Representation);
        let below = depth.saturating_add(1);
        let test = match key {
            Type::Array(element) => {
                self.record_test(element, below)?;
                structural_test(key)
            }
            Type::Tuple(elements) => {
                for element in elements {
                    self.record_test(element, below)?;
                }
                structural_test(key)
            }
            Type::Union(members) => {
                for member in members {
                    self.record_test(member, below)?;
                }
                structural_test(key)
            }
            Type::Object { fields, index } => {
                if let Some(index) = index {
                    self.record_test(&index.value, below)?;
                }
                for field in fields.values() {
                    self.record_test(&field.ty, below)?;
                }
                structural_test(key)
            }
            Type::Function { params, ret, .. } => {
                for param in params {
                    self.record_test(param, below)?;
                }
                self.record_test(ret, below)?;
                structural_test(key)
            }
            Type::Number
            | Type::NumberLiteral(_)
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::Uint8Array
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Null
            | Type::Undefined
            | Type::Void
            | Type::Unknown => structural_test(key),
            // A type parameter's value is known by its representation.
            Type::TypeVar(_) => FieldNarrowingTest::Representation,
            Type::InterfaceRef { mangled, args, .. } => {
                // The test the type's lowering built (`interfaces`), of an
                // interface of no type argument.
                let interface = self
                    .interfaces
                    .tests
                    .get(mangled)
                    .and_then(Option::as_ref)
                    .filter(|_| args.is_empty())
                    .cloned();
                // A defence: the lowering produces a reference to an
                // interface only with its test.
                let Some(interface) = interface else {
                    return Err(internal(
                        "no runtime test of an interface the lowering does not express",
                    )
                    .into());
                };
                // The table keeps a copy of the members.
                let parts = interface.members.values().fold(0u64, |parts, member| {
                    parts.saturating_add(copy_parts(&member.ty))
                });
                self.charge_test(parts)?;
                for member in interface.members.values() {
                    self.record_test(&member.ty, below)?;
                }
                FieldNarrowingTest::Interface(interface)
            }
            // A defence: the lowering produces none of these (INT-005),
            // and `peel` leaves no alias, refinement or read-only view.
            Type::ClassRef { .. }
            | Type::NumberEnum { .. }
            | Type::StringEnum { .. }
            | Type::Alias { .. }
            | Type::AliasRef { .. }
            | Type::GenericParam { .. }
            | Type::Refined { .. }
            | Type::Readonly(_)
            | Type::TemplateLiteral { .. }
            | Type::Never
            | Type::NonPrimitive
            | Type::KeyOf(_)
            | Type::IndexedAccess { .. }
            | Type::Error => {
                return Err(internal(&format!(
                    "no runtime test of the type `{key:?}`, which the lowering does not produce"
                ))
                .into());
            }
        };
        self.typed_ast.runtime_type_tests.insert(key.clone(), test);
        Ok(())
    }

    /// `parts` copied into the table, against `MAX_COPIED_TYPE_PARTS`.
    fn charge_test(&mut self, parts: u64) -> Step<()> {
        self.charge_test_parts(parts)
            .map_err(|exceeded| Stop::Failed(exceeded.into_failure(None)))
    }
}

/// The deepest `record_test` recurses, counted from 0 at an expression's
/// type: through a type of the tree (`MAX_TYPE_DEPTH` levels) to an
/// interface at its deepest level, and through a member of the interface,
/// which is within the type limits too (`interfaces`).
const MAX_TEST_DEPTH: u32 = MAX_TYPE_DEPTH.saturating_mul(2).saturating_sub(1);

/// The test of the structural type `key`: itself as a `Shape` where the
/// back end can test every value of it, its `Representation` otherwise (a
/// bigint literal).
fn structural_test(key: &Type) -> FieldNarrowingTest {
    if is_testable(key) {
        FieldNarrowingTest::Shape(key.clone())
    } else {
        FieldNarrowingTest::Representation
    }
}

/// Whether the back end can test every value of `ty` structurally
/// (upstream's `runtime_type_is_testable`). A function is tested as a
/// function whatever its signature. Iterative: a type is as deep as the
/// type limits allow.
fn is_testable(ty: &Type) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty.peel() {
            Type::Null
            | Type::Undefined
            | Type::Void
            | Type::Number
            | Type::NumberLiteral(_)
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::BigInt
            | Type::Uint8Array
            | Type::Unknown
            | Type::Function { .. }
            | Type::NumberEnum { .. }
            | Type::StringEnum { .. }
            | Type::ClassRef { .. } => {}
            Type::Array(element) => pending.push(element),
            Type::Tuple(elements) => pending.extend(elements.iter()),
            Type::Union(members) => pending.extend(members.iter()),
            Type::Object { fields, index } => {
                if let Some(index) = index {
                    pending.push(&index.value);
                }
                pending.extend(fields.values().map(|field| &field.ty));
            }
            // What the back end has no structural test of (upstream's
            // `_ => false`, and a reference to an interface or a recursive
            // alias, see the module documentation). `peel` leaves no
            // alias, refinement or read-only view here. Of these a
            // structural type the lowering produces holds a bigint
            // literal only: a type parameter or an interface inside one
            // is a defence until INT-005 (`interfaces`, `is_structural`).
            Type::AliasRef { .. }
            | Type::InterfaceRef { .. }
            | Type::BigIntLiteral(_)
            | Type::TemplateLiteral { .. }
            | Type::Error
            | Type::Never
            | Type::TypeVar(_)
            | Type::GenericParam { .. }
            | Type::Refined { .. }
            | Type::Alias { .. }
            | Type::Readonly(_)
            | Type::NonPrimitive
            | Type::KeyOf(_)
            | Type::IndexedAccess { .. } => return false,
        }
    }
    true
}

fn internal(message: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}
