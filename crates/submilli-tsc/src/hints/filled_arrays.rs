//! The repair of an array made and filled with no type argument (`new
//! Array(3).fill(0)`; PRF-065, row `filled-array-element`): the runtime's
//! prelude types it `unknown[]`, where TypeScript's library says `any[]`, so
//! a program written for that has an error where it uses the array or an
//! element of it (TS2322, TS2345, TS2571, TS18046). The repair is the type
//! argument, `new Array<number>(3).fill(0)`: the element type of the array
//! the place asks for, else the type of the value it is filled with. An array
//! filled with another such array gets both (`new Array<number[]>(2).fill(new
//! Array<number>(2).fill(0))`). A place that takes no such value has an error
//! of its own, and no repair here; a type that nothing tells, or whose name
//! does not mean it there, is asked for in words.
//!
//! It is given where the error's value is such an array, an element or a
//! spread of one, what a callback gives an array of them, or a variable of no
//! written type that holds one.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use super::rank::count;
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    Diagnostic, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId,
};
use crate::sources::text_of;

/// The codes of a use of a value of type `unknown` that no family hints:
/// TS2571 (of an expression) and TS18046 (of a name).
const UNKNOWN_CODES: [i32; 2] = [2571, 18046];

/// The code of a value of a type not assignable.
const ASSIGNED_CODE: i32 = 2322;

/// The code of an argument of the wrong type.
const ARGUMENT_CODE: i32 = 2345;

/// The most steps from an error's value to the array: reads, names and
/// callbacks.
const STEPS: usize = 8;

/// The longest type the repair writes, and so the most parts of one it reads.
const SHOWN: usize = 80;

/// The longest text the repair writes, of arrays one in another.
const REWRITTEN: usize = 200;

/// Why the array needs its type argument.
const LABEL: &str =
    "`new Array(n)` with no type argument is an `unknown[]`; write the type of its elements";

/// Whether an error of `code` that no family hints may be of such an array.
pub(super) fn may_be_of_unknown(code: i32) -> bool {
    UNKNOWN_CODES.contains(&code)
}

/// The type of an array's elements, as the repair writes it.
enum Element {
    /// This type.
    Told(TypeId),
    /// One that neither the place nor the value tells, or whose name means
    /// another type where the array is made.
    Untold,
    /// None: with the type of the value, the error stays.
    AnotherError,
}

/// The use the program makes of a `new Array(n).fill(v)` of no type argument.
struct FilledArray {
    /// The array's own call of `fill`.
    call: Node,
    /// How many reads of an element there are from it to the error's value.
    reads: usize,
    /// The type of the error's value where it is used, where that is known.
    target: Option<TypeId>,
}

impl Hinter<'_, '_, '_, '_> {
    /// The repair of the error `diagnostic` at `node`, where its value is or
    /// comes from a `new Array(n).fill(v)` of no type argument.
    pub(super) fn filled_array_repair(
        &mut self,
        diagnostic: &Diagnostic,
        node: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        let (value, target) = match diagnostic.code {
            ASSIGNED_CODE | ARGUMENT_CODE => match self.checked_against(node) {
                Some(checked) => (checked.value, Some(checked.target)),
                None => (node, None),
            },
            code if may_be_of_unknown(code) => (node, None),
            _ => return Ok(None),
        };
        self.checker.begin_query();
        let Some(filled) = self.filled_array(value, target) else {
            return Ok(None);
        };
        let nested = self.nested_forms(filled.call);
        let (Some(&(outer, _)), Some(&(inner, value))) = (nested.first(), nested.last()) else {
            return Ok(None);
        };
        let note = Help::Note {
            text: format!(
                "{LABEL}, with each type that is stored there later: `new Array<T>(n).fill(v)`"
            ),
        };
        let element = match self.element_of(&filled, nested.len(), value, outer) {
            Element::Told(element) => element,
            Element::Untold => return Ok(Some(note)),
            Element::AnotherError => return Ok(None),
        };
        let Some(replacement) = self.type_arguments(&nested, element) else {
            return Ok(Some(note));
        };
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, outer);
        Ok(Some(Help::Rewrite {
            span: self.files.span(root, outer.end(ast), inner.end(ast))?,
            replacement,
            label: LABEL.to_owned(),
        }))
    }

    /// The array that `value`, of an error at the type `target`, is or comes
    /// from. Bounded by [`STEPS`].
    fn filled_array(&mut self, value: Node, target: Option<TypeId>) -> Option<FilledArray> {
        let ast = self.ast;
        let (mut at, mut target) = (value, target);
        let mut reads = 0_usize;
        for _ in 0..STEPS {
            self.work.spend(1);
            if at.is_nil() {
                return None;
            }
            at = skip_parentheses(ast, at);
            match at.kind(ast) {
                SyntaxKind::NonNullExpression => at = at.expression(ast),
                SyntaxKind::Identifier => {
                    at = self.inferred_initializer(at)?;
                }
                SyntaxKind::ElementAccessExpression => {
                    if !self.is_number(at.argument_expression(ast)) {
                        return None;
                    }
                    at = at.expression(ast);
                    reads = reads.saturating_add(1);
                }
                SyntaxKind::SpreadElement => {
                    at = at.expression(ast);
                    reads = reads.saturating_add(1);
                    target = None;
                }
                SyntaxKind::CallExpression => {
                    if self.filled_with_no_type(at).is_some() {
                        return Some(FilledArray {
                            call: at,
                            reads,
                            target,
                        });
                    }
                    // (`Array.from({ length: n }, () => new Array(m).fill(0))`.)
                    if !self.is_of_unknown_arrays(at) {
                        return None;
                    }
                    let callback = skip_parentheses(ast, at.arguments(ast).iter().last()?);
                    if callback.kind(ast) != SyntaxKind::ArrowFunction {
                        return None;
                    }
                    at = callback.body(ast);
                    match reads.checked_sub(1) {
                        Some(left) => reads = left,
                        None => target = Some(self.element_asked(target?)?),
                    }
                }
                _ => return None,
            }
        }
        None
    }

    /// Whether `key` is of a number type: that of an element.
    fn is_number(&mut self, key: Node) -> bool {
        self.fact_type(key).is_some_and(|ty| {
            let flags = self.checker.ty(ty).flags;
            flags.intersects(TypeFlags::NUMBER_LIKE)
        })
    }

    /// The type the checker recorded for the expression `node`.
    fn fact_type(&mut self, node: Node) -> Option<TypeId> {
        self.checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
    }

    /// The constructor and the value of `call`, and of each array of no type
    /// argument that the one before is filled with (`new Array(2).fill(new
    /// Array(2).fill(0))`), the outer first, up to [`STEPS`].
    fn nested_forms(&mut self, call: Node) -> Vec<(Node, Node)> {
        let mut forms = Vec::new();
        let mut next = Some(call);
        while let Some((constructor, value)) =
            next.take().and_then(|call| self.filled_with_no_type(call))
        {
            self.work.spend(1);
            forms.push((constructor, value));
            let value = skip_parentheses(self.ast, value);
            if forms.len() < STEPS && value.kind(self.ast) == SyntaxKind::CallExpression {
                next = Some(value);
            }
        }
        forms
    }

    /// The type arguments of the arrays `nested`, the outer first, the
    /// innermost of `element`: the text from after the outer constructor to
    /// after the inner one.
    fn type_arguments(&mut self, nested: &[(Node, Node)], element: TypeId) -> Option<String> {
        let ast = self.ast;
        let mut written = String::new();
        let mut element = element;
        let mut after: Option<Node> = None;
        for &(constructor, _) in nested.iter().rev() {
            let shown = self.checker.type_to_string_exported(element);
            self.work.spend(count(shown.len()));
            if shown.len() > SHOWN {
                return None;
            }
            let between = match after {
                Some(inner) => {
                    let root = crate::ast::get_source_file_of_node(ast, constructor);
                    let start = usize::try_from(constructor.end(ast)).ok()?;
                    let end = usize::try_from(inner.end(ast)).ok()?;
                    let text = text_of(FileLike::Source(root).text(ast).get(start..end)?);
                    self.work.spend(count(text.len()));
                    text
                }
                None => String::new(),
            };
            written = format!("<{shown}>{between}{written}");
            if written.len() > REWRITTEN {
                return None;
            }
            after = Some(constructor);
            element = self.checker.create_array_type(element);
        }
        Some(written)
    }

    /// The initializer of the variable that `name` reads, where nothing else
    /// states its type.
    fn inferred_initializer(&mut self, name: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(name);
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        (!declaration.is_nil()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && declaration.type_(ast).is_nil())
        .then(|| declaration.initializer(ast))
        .filter(|initializer| !initializer.is_nil())
    }

    /// The constructor and the value of `call`, where it is a `new
    /// Array(n).fill(v)` with no type argument, nor a cast that gives one.
    fn filled_with_no_type(&mut self, call: Node) -> Option<(Node, Node)> {
        let ast = self.ast;
        let member = skip_parentheses(ast, call.expression(ast));
        if !matches!(
            member.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return None;
        }
        let form = skip_parentheses(ast, member.expression(ast));
        if form.kind(ast) != SyntaxKind::NewExpression
            || form.type_arguments(ast).iter().next().is_some()
            || crate::filled_length::filled_receiver(self.checker, ast, form).is_none()
        {
            return None;
        }
        let constructor = form.expression(ast);
        // (`new (Array<string>)(n)` has its own.)
        if skip_parentheses(ast, constructor).kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        Some((constructor, call.arguments(ast).iter().next()?))
    }

    /// Whether `call` gives an array of arrays of `unknown`.
    fn is_of_unknown_arrays(&mut self, call: Node) -> bool {
        self.checker
            .typed_facts()
            .expression(call)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
            .and_then(|ty| self.element_asked(ty))
            .and_then(|row| self.element_asked(row))
            .is_some_and(|element| {
                let flags = self.checker.ty(element).flags;
                flags.intersects(TypeFlags::UNKNOWN)
            })
    }

    /// The element type of the array type `target`.
    fn element_asked(&mut self, target: TypeId) -> Option<TypeId> {
        let array = self.checker.get_non_nullable_type(target);
        self.checker
            .is_array_type(array)
            .then(|| self.checker.get_element_type_of_array_type(array))
            .filter(|element| !element.is_nil())
    }

    /// The type to write of the innermost elements of `filled`, `forms` arrays
    /// deep, each of the value `value`: that the place asks for, where it
    /// takes the value; else the value's own, where the place asks for none
    /// or reads an element, and it tells what is stored later (no `null`, and
    /// no empty array). `at`: where it is written.
    fn element_of(&mut self, filled: &FilledArray, forms: usize, value: Node, at: Node) -> Element {
        let Some(ty) = self.fact_type(value) else {
            return Element::Untold;
        };
        let literal = self.checker.get_widened_literal_type_exported(ty);
        let own = self.checker.get_widened_type_exported(literal);
        if let Some(target) = filled.target {
            // The place's type of one of the innermost elements, or of an
            // array of the value's where the reads go past them.
            let mut asked = Some(target);
            for _ in filled.reads..forms {
                asked = asked.and_then(|array| self.element_asked(array));
            }
            let mut given = Some(ty);
            for _ in forms..filled.reads {
                given = given.and_then(|array| self.element_asked(array));
            }
            let (Some(asked), Some(given)) = (asked, given) else {
                return Element::AnotherError;
            };
            let written = skip_parentheses(self.ast, value);
            let literal = matches!(
                written.kind(self.ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
            );
            // (A literal is held there alone, at whatever type takes it.)
            let takes = self.checker.is_type_assignable_in_profile(given, asked)
                || literal && self.checker.is_type_assignable_to_exported(given, asked);
            if !takes {
                // (A literal's type is the place's: `[0, "a"]` at a tuple.)
                let nothing = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NULLABLE;
                return if literal || self.checker.ty(given).flags.intersects(nothing) {
                    Element::Untold
                } else {
                    Element::AnotherError
                };
            }
            if filled.reads == 0 {
                return if self.is_written_at(asked, at, true) {
                    Element::Told(asked)
                } else {
                    Element::Untold
                };
            }
        }
        let untold = TypeFlags::NULLABLE | TypeFlags::NEVER;
        if self.checker.ty(own).flags.intersects(untold) || !self.is_written_at(own, at, false) {
            return Element::Untold;
        }
        Element::Told(own)
    }

    /// Whether what the printer writes for `ty` means it at `at`, and the
    /// repair can write it: no `unknown`, and none within it but where `open`.
    fn is_written_at(&mut self, ty: TypeId, at: Node, open: bool) -> bool {
        let mut left = SHOWN;
        let unknown = TypeFlags::ANY_OR_UNKNOWN;
        !self.checker.ty(ty).flags.intersects(unknown) && self.is_named_at(ty, at, open, &mut left)
    }

    /// Whether each name of the type `ty` resolves at `at` to its own symbol.
    /// Not of a function's type, nor of one of `never`, nor of `unknown` but
    /// where `open`. Bounded by `left`, the parts it still reads.
    fn is_named_at(&mut self, ty: TypeId, at: Node, open: bool, left: &mut usize) -> bool {
        self.work.spend(1);
        let Some(fewer) = left.checked_sub(1) else {
            return false;
        };
        *left = fewer;
        let data = self.checker.ty(ty);
        let (flags, symbol) = (data.flags, data.symbol);
        if let Some(alias) = data.alias.as_ref().filter(|alias| alias.symbol.is_some()) {
            let (symbol, arguments) = (alias.symbol, alias.type_arguments.clone());
            return self.is_symbol_named_at(symbol, at)
                && self.are_named_at(&arguments, at, open, left);
        }
        if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
            return open;
        }
        if flags.intersects(TypeFlags::ENUM_LIKE) {
            return self.is_symbol_named_at(symbol, at);
        }
        if flags.intersects(TypeFlags::PRIMITIVE) {
            // (`unique symbol` is no type to write here.)
            return !flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL);
        }
        if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
            let members = self.checker.ty(ty).types().to_vec();
            return self.are_named_at(&members, at, open, left);
        }
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            // (`this` has its class's symbol.)
            return symbol.is_some()
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::TYPE_PARAMETER)
                && self.is_symbol_named_at(symbol, at);
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return false;
        }
        if self.checker.is_array_type(ty) || self.checker.is_tuple_type_exported(ty) {
            let elements = self.checker.get_type_arguments(ty).to_vec();
            return self.are_named_at(&elements, at, open, left);
        }
        if symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE)
        {
            let arguments = if self
                .checker
                .ty(ty)
                .object_flags
                .intersects(ObjectFlags::REFERENCE)
            {
                self.checker.get_type_arguments(ty).to_vec()
            } else {
                Vec::new()
            };
            // (A class's or an interface's last may be its own `this`.)
            let arguments: Vec<TypeId> = arguments
                .into_iter()
                .filter(|&argument| argument != ty)
                .collect();
            return self.is_symbol_named_at(symbol, at)
                && self.are_named_at(&arguments, at, open, left);
        }
        // An object type written out, of properties alone.
        for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
            if !self.checker.get_signatures_of_type(ty, kind).is_empty() {
                return false;
            }
        }
        if !self.checker.get_index_infos_of_type(ty).is_empty() {
            return false;
        }
        let members = self.checker.get_properties_of_type(ty).to_vec();
        members.len() <= *left
            && members.into_iter().all(|member| {
                let member = self.checker.get_type_of_symbol(member);
                self.is_named_at(member, at, open, left)
            })
    }

    /// Whether [`Self::is_named_at`] holds of each of `types`.
    fn are_named_at(&mut self, types: &[TypeId], at: Node, open: bool, left: &mut usize) -> bool {
        types.len() <= *left && types.iter().all(|&ty| self.is_named_at(ty, at, open, left))
    }

    /// Whether the name of the type `symbol` is that symbol's at `at`.
    fn is_symbol_named_at(&mut self, symbol: SymbolId, at: Node) -> bool {
        let name = self
            .ast
            .names
            .text(&self.checker.sym(symbol).name)
            .to_string();
        let mut found = self
            .checker
            .resolve_name_exported(&name, at, SymbolFlags::TYPE, false);
        if found.is_nil() {
            return false;
        }
        if self.checker.sym(found).flags.intersects(SymbolFlags::ALIAS) {
            found = self.checker.resolve_alias(found);
        }
        self.checker.get_merged_symbol_exported(found)
            == self.checker.get_merged_symbol_exported(symbol)
    }
}
