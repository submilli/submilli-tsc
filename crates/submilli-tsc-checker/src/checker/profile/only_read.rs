//! A parameter that its function only reads (PRF-367, D-1923).
//!
//! Rows `array-invariance` (O-20), `writable-member-invariance` (O-21),
//! `readonly-member-view` (O-22) and `index-variance` (O-47) refuse a value at a
//! wider type as a write through that type may put there what the value's own
//! has no place for. `function show(r: Record<string, unknown>): string { return
//! Object.keys(r).join(","); }` writes nothing, so a `{ a: number }` given to it
//! stays one: at a call whose function is known, the argument relates to such a
//! parameter as to its deeply read-only form ([`RunOf::OnlyRead`]). The other
//! rows stay: `optional-member-width` (O-33) is of what a read finds.
//!
//! A parameter is one where nothing reached from it is written, deleted, kept,
//! given back, thrown, held by a function that outlives the call, or given to a
//! call but at a parameter of the same kind or of a read-only type
//! (`only_read_walk`). What a function gives a second one is asked of that one's
//! parameter: the parameters that need each other are told together, each
//! walked once in a program, and one that nothing writes is only read, though it
//! needs itself.
//!
//! The function is known where the callee is one that is written there, or a name
//! that is surely of a declaration or of a variable that holds one
//! (`sure_functions`). Whether it is another value too does not matter: this call
//! runs it.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::functions_called::parameters_given;
use super::relations::{PairPlace, RunOf, Undecided};
use super::written_types::WrittenNames;
use super::written_values::past_transparent;
use crate::prelude::*;

/// Most names from a callee to the function it is (`const again = f`).
const NAMES_DEEP: usize = 16;

/// Most types that a parameter's is made of, where it is asked whether it is
/// read-only, and most members of them.
const TYPES: usize = 256;
const MEMBERS: usize = 4096;

/// What the calls of a program asked.
#[derive(Default)]
pub(super) struct OnlyRead {
    /// By parameter: whether its function only reads it.
    told: FxHashMap<Node, bool>,
    /// By type: whether nothing is written through it.
    read_only: FxHashMap<TypeId, bool>,
    /// While parameters are walked: a site that is met then is checked later
    /// ([`Checker::defers_nested`]), so that no walk begins within another.
    pub(super) walking: bool,
}

impl Checker<'_> {
    /// What the relation of the argument of `call` at `place` runs for: a
    /// parameter that its function only reads takes it by its read-only form.
    /// Undecided where the files are not checked yet.
    pub(super) fn run_of_argument(
        &mut self,
        call: Node,
        place: PairPlace,
    ) -> Result<RunOf, Undecided> {
        let ast = self.ast;
        let (PairPlace::Argument(position) | PairPlace::Rest(position)) = place else {
            return Ok(RunOf::Plain);
        };
        if call.kind(ast) != SyntaxKind::CallExpression
            || !matches!(
                past_transparent(ast, call.expression(ast)).kind(ast),
                SyntaxKind::Identifier | SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            )
        {
            return Ok(RunOf::Plain);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        let mut names = self.written_names();
        names.follow_aliases();
        let is_only_read = self
            .known_function(call.expression(ast), &mut names)
            .zip(usize::try_from(position).ok())
            .and_then(|(function, position)| {
                parameter_at(ast, &parameters_given(ast, function), position)
            })
            .is_some_and(|parameter| {
                self.is_parameter_only_read(parameter, get_source_file_of_node(ast, call))
            });
        Ok(if is_only_read {
            RunOf::OnlyRead
        } else {
            RunOf::Plain
        })
    }

    /// The function that a call of `callee` surely runs, whose body is the
    /// program's: written there, or one that a name declares, or that a variable
    /// that nothing assigns again is initialized with.
    pub(super) fn known_function(
        &mut self,
        callee: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<Node> {
        let ast = self.ast;
        let mut value = past_transparent(ast, callee);
        for _ in 0..NAMES_DEEP {
            match value.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => return Some(value),
                SyntaxKind::Identifier => {}
                _ => return None,
            }
            let symbol = self.sure_value(value, names)?;
            let bound = self.sym(symbol).value_declaration;
            if bound.is_nil() {
                return None;
            }
            match bound.kind(ast) {
                // (Of overloads, the one that has the body.)
                SyntaxKind::FunctionDeclaration => {
                    return self
                        .sym(symbol)
                        .declarations
                        .iter()
                        .copied()
                        .find(|declaration| {
                            declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                                && declaration.body(ast).is_some()
                        });
                }
                SyntaxKind::VariableDeclaration => value = self.initial_value(symbol, bound)?,
                _ => return None,
            }
        }
        None
    }

    /// Whether the function of the parameter `parameter` only reads it (the
    /// module documentation). Asked where the files are checked. The parameters
    /// that it needs are walked one after another, whatever functions call each
    /// other, and each once in a program. A function of a file that is not checked
    /// yet may write: a walk would check its body before its file does. (Only where
    /// files import each other is one met: `file` is the one whose check ends.)
    fn is_parameter_only_read(&mut self, parameter: Node, file: Node) -> bool {
        if let Some(&known) = self.strict_check.only_read.told.get(&parameter) {
            return known;
        }
        if std::mem::replace(&mut self.strict_check.only_read.walking, true) {
            return false;
        }
        let site = self.enter_no_site();
        // By a parameter, those whose functions give it what they are given.
        let mut needed_by: FxHashMap<Node, Vec<Node>> = FxHashMap::default();
        let mut written = Vec::new();
        let mut met = FxHashSet::default();
        let mut pending = vec![parameter];
        while let Some(parameter) = pending.pop() {
            if !met.insert(parameter) {
                continue;
            }
            match self.strict_check.only_read.told.get(&parameter) {
                Some(true) => continue,
                Some(false) => {
                    written.push(parameter);
                    continue;
                }
                None => {}
            }
            let of = get_source_file_of_node(self.ast, parameter);
            let is_checked = of == file || self.source_file_links.get(of).type_checked;
            let needed = is_checked.then(|| self.parameters_needed(parameter));
            match needed.flatten() {
                None => written.push(parameter),
                Some(needed) => {
                    for inner in needed {
                        needed_by.entry(inner).or_default().push(parameter);
                        pending.push(inner);
                    }
                }
            }
        }
        while let Some(parameter) = written.pop() {
            if met.remove(&parameter) {
                self.strict_check.only_read.told.insert(parameter, false);
                written.extend(needed_by.remove(&parameter).unwrap_or_default());
            }
        }
        for read in met {
            self.strict_check.only_read.told.insert(read, true);
        }
        self.leave_no_site(site);
        self.strict_check.only_read.walking = false;
        self.strict_check.only_read.told.get(&parameter) == Some(&true)
    }

    /// Whether no value is written through the type `ty`, at any depth: each of
    /// its members and elements is read-only, and none is a function, which may
    /// write what holds it.
    pub(super) fn is_read_only_type(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.strict_check.only_read.read_only.get(&ty) {
            return known;
        }
        let is_read_only = self.find_whether_read_only(ty);
        self.strict_check
            .only_read
            .read_only
            .insert(ty, is_read_only);
        is_read_only
    }

    fn find_whether_read_only(&mut self, ty: TypeId) -> bool {
        let mut left = MEMBERS;
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if self.is_copied(ty) || !met.insert(ty) {
                continue;
            }
            let flags = self.ty(ty).flags;
            if met.len() > TYPES {
                return false;
            }
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(self.ty(ty).types_list().iter().copied());
                continue;
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                return false;
            }
            if self.is_array_or_tuple_type(ty) {
                if !self.is_readonly_array_type(ty)
                    && (!self.is_tuple_type(ty) || self.is_mutable_tuple_type(ty))
                {
                    return false;
                }
                pending.extend(self.get_type_arguments(ty).iter().copied());
                continue;
            }
            // (One of no member says nothing of what it is given, nor does a mapped
            // type over a type parameter: `Readonly<T>`.)
            if self.is_empty_object_type(ty) || self.is_generic_mapped_type(ty) {
                return false;
            }
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                if !self.get_signatures_of_type(ty, kind).is_empty() {
                    return false;
                }
            }
            for &info in self.get_index_infos_of_type(ty).iter() {
                if !self.index_info(info).is_readonly {
                    return false;
                }
                pending.push(self.index_info(info).value_type);
            }
            for &property in self.get_properties_of_type(ty).iter() {
                left = left.saturating_sub(1);
                if left == 0 || !self.is_readonly_symbol(property) {
                    return false;
                }
                pending.push(self.get_type_of_symbol(property));
            }
        }
        true
    }

    /// Whether a value of the type `ty` is a primitive, which is a copy wherever it
    /// goes. One of `void` may be any value: a function that returns one may stand
    /// for one that returns `void`.
    pub(super) fn is_copied(&mut self, ty: TypeId) -> bool {
        self.is_all_primitive(ty)
            && !self
                .union_members(ty)
                .into_iter()
                .any(|member| self.ty(member).flags.intersects(TypeFlags::VOID))
    }

    /// Whether a value of the type `ty` holds primitives alone, whatever else its
    /// own type may list: where it is an array, a tuple or a container of the
    /// library's, whose elements no wider type leaves out.
    pub(super) fn holds_primitives(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            self.is_copied(member)
                || self
                    .elements_of_a_container(member)
                    .is_some_and(|elements| {
                        elements.into_iter().all(|each| {
                            self.is_copied(each) || self.ty(each).flags.intersects(TypeFlags::NEVER)
                        })
                    })
        })
    }

    /// Whether the entries that a value of the type `ty` is of hold primitives
    /// alone, each a tuple made with it (`Object.entries(p)`).
    pub(super) fn lists_primitives(&mut self, ty: TypeId) -> bool {
        self.elements_of_a_container(ty).is_some_and(|entries| {
            entries.into_iter().all(|entry| {
                self.is_tuple_type(entry)
                    && self
                        .get_type_arguments(entry)
                        .iter()
                        .all(|&each| self.is_copied(each))
            })
        })
    }

    /// Whether each member of `ty` is an array, a tuple or a container of the
    /// library's.
    pub(super) fn is_a_container(&mut self, ty: TypeId) -> bool {
        self.union_members(ty)
            .into_iter()
            .all(|member| self.is_copied(member) || self.elements_of_a_container(member).is_some())
    }

    /// Whether a value of the type `ty` may be a function.
    pub(super) fn may_be_called(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            self.ty(member).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
                || !self
                    .get_signatures_of_type(member, SignatureKind::CALL)
                    .is_empty()
        })
    }

    /// The types of what a value of the type `ty` holds, where it is an array, a
    /// tuple or a container of the default library's.
    fn elements_of_a_container(&mut self, ty: TypeId) -> Option<Vec<TypeId>> {
        if !self.is_array_or_tuple_type(ty) {
            let data = self.ty(ty);
            let symbol = data.symbol;
            if !data.object_flags.intersects(ObjectFlags::REFERENCE) || symbol.is_nil() {
                return None;
            }
            let declaration = self.sym(symbol).declarations.first().copied()?;
            if !self.is_prelude_declaration(declaration) {
                return None;
            }
        }
        let arguments = self.get_type_arguments(ty).to_vec();
        (!arguments.is_empty() || self.is_tuple_type(ty)).then_some(arguments)
    }
}

/// The one of `parameters`, a function's, that a call's argument at `position` is given to;
/// none past the last.
pub(super) fn parameter_at(ast: &Ast, parameters: &[Node], position: usize) -> Option<Node> {
    parameters.get(position).copied().or_else(|| {
        parameters
            .last()
            .copied()
            .filter(|&last| has_dot_dot_dot_token(ast, last))
    })
}
