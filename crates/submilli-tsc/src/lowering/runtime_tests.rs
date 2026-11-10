//! The typed AST's `runtime_type_tests` (`docs/runtime-contract.md` §2.1):
//! for the type of every expression the lowering pushes, the structural
//! test the back end reads (as upstream's `record_runtime_type_test`,
//! `infer/classes.rs`, fills the table), with the tests of the types that
//! type holds, for the types the first lowering produces (D-154). The test
//! of an interface, a class or an enum (`InterfaceNarrowingTest`, class
//! fields, enum members) is INT-014's and INT-005's: the lowering produces
//! none yet, and an internal failure stands for it.

use submilli_tsc_contract::Type;
use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::typed_ast::FieldNarrowingTest;

use super::script::{Lowerer, Step};

impl Lowerer<'_, '_> {
    /// The runtime test of `ty`: once per type, with the tests of a function
    /// type's parameters and result. Every type of the subset is testable
    /// in both of the table's modes (`General` and `AllowAliasRefs`, which
    /// differ for a recursive reference only), so a type's test is its
    /// `Shape`.
    pub(super) fn record_runtime_type_test(&mut self, ty: &Type) -> Step<()> {
        // The table's key is `erase_generic_params(ty.peel())`; the subset
        // has no alias and no type parameter, so the key is the type.
        let key = ty.peel();
        if self.typed_ast.runtime_type_tests.contains_key(key) {
            return Ok(());
        }
        match key {
            Type::Function { params, ret, .. } => {
                for param in params {
                    self.record_runtime_type_test(param)?;
                }
                self.record_runtime_type_test(ret)?;
            }
            Type::Number
            | Type::NumberLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Void => {}
            other => {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: format!(
                        "lowering: no runtime test of the type `{other:?}`, which the first lowering does not produce"
                    ),
                }
                .into());
            }
        }
        // `runtime_type_is_testable` holds for every type of the subset: its
        // test is its shape. The key and the shape are copies.
        let parts = super::types::copy_parts(&key);
        self.charge_runtime_test_parts(parts.saturating_mul(2))?;
        self.typed_ast
            .runtime_type_tests
            .insert(key.clone(), FieldNarrowingTest::Shape(key.clone()));
        Ok(())
    }
}
