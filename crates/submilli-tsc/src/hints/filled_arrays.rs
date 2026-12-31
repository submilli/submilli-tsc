//! The repair of an array made and filled with no type argument (`new
//! Array(3).fill(null)`; PRF-065, row `filled-array-element`; and
//! `Array(n).fill(v)`, PRF-321, row `filled-array-call`): its elements
//! are of the widened type of the value it is filled with, where TypeScript's
//! library says `any[]`, so a program written for that has an error where it
//! stores a value of another type there (`a[0] = 1`), or uses the array where
//! its elements are of another (`("a" | "b")[]`). The repair is the type
//! argument, `new Array<number | null>(3).fill(null)`: the type of the value
//! with that of what is stored, or the element type the place asks for. An
//! array filled with another such array gets both (`new Array<(number |
//! null)[]>(2).fill(new Array<number | null>(2).fill(null))`). A place that
//! takes no such value has an error of its own, and no repair here; a type
//! that nothing tells, or whose name does not mean it there, is asked for in
//! words. `Array(n).fill(v)`, without `new`, gets the same repair.
//!
//! It is given where the error's value, or the array it is stored in, is such
//! an array, an element or a spread of one, what a callback gives an array of
//! them, or a variable, a field or a member of no written type that holds one;
//! and where another array is stored in such a variable or field.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use super::assign::RELATION;
use super::rank::count;
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    Diagnostic, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeFlags,
    TypeId,
};
use crate::sources::text_of;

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
const LABEL: &str = "`new Array(n).fill(v)` with no type argument is an array of the type of `v`; write the type of its elements";

/// The same of `Array(n).fill(v)`.
const CALL_LABEL: &str = "`Array(n).fill(v)` with no type argument is an array of the type of `v`; write the type of its elements";

/// The same of either, where the check of `v` came back to the array, so that
/// it is an `unknown[]`.
const UNTOLD_LABEL: &str = "nothing tells the type of an array filled with a value that depends on the array itself; write the type of its elements";

/// The methods of an array that store arguments as its elements, each with
/// the position of the first it stores.
const STORES: [(&str, usize); 4] = [("push", 0), ("unshift", 0), ("fill", 0), ("splice", 2)];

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

/// A `new Array(n).fill(v)`, or `Array(n).fill(v)`, of no type argument, and a use of it.
struct FilledArray {
    /// The array's own call of `fill`.
    call: Node,
    /// How many reads of an element there are from it to the value used.
    reads: usize,
    /// The type of that value.
    used: Use,
}

/// What the program asks of a value that comes from such an array.
#[derive(Clone, Copy)]
enum Use {
    /// To be of this type.
    At(TypeId),
    /// To take a value of this type, stored in its place.
    Stores(TypeId),
}

/// Where a value is stored, that an array may be repaired to take.
struct Stored {
    /// The assignment's target, or the array whose method takes the value.
    place: Node,
    /// How many reads of an element there are from what `place` is to where
    /// the value is.
    reads: usize,
    /// The first [`SHOWN`] values stored there at once: the method's
    /// arguments, or the elements of the literal the value is one of.
    values: Vec<Node>,
}

impl Use {
    /// The same of the type `ty`.
    fn of(self, ty: TypeId) -> Self {
        match self {
            Self::At(_) => Self::At(ty),
            Self::Stores(_) => Self::Stores(ty),
        }
    }

    fn ty(self) -> TypeId {
        match self {
            Self::At(ty) | Self::Stores(ty) => ty,
        }
    }
}

impl Hinter<'_, '_, '_, '_> {
    /// The repair of the error `diagnostic` at `node`, where its value is or
    /// comes from a `new Array(n).fill(v)` of no type argument, or is stored
    /// in one.
    pub(super) fn filled_array_repair(
        &mut self,
        diagnostic: &Diagnostic,
        node: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        if !matches!(diagnostic.code, ASSIGNED_CODE | ARGUMENT_CODE) {
            return Ok(None);
        }
        let Some(checked) = self.checked_against(node) else {
            return Ok(None);
        };
        self.checker.begin_query();
        let used = match self.filled_array(checked.value, 0, Use::At(checked.target)) {
            Some(filled) => self.repair_of(&filled, None)?,
            None => None,
        };
        if matches!(used, Some(Help::Rewrite { .. })) {
            return Ok(used);
        }
        // (`xs[0] = b[0]` of two such arrays: that of `xs` may be told where
        // that of `b` is not.)
        let stored = self.stored_repair(checked.value, checked.source)?;
        Ok(match stored {
            Some(Help::Rewrite { .. }) => stored,
            _ => used.or(stored),
        })
    }

    /// The repair of the array that `value`, of the type `source`, is stored
    /// in.
    fn stored_repair(
        &mut self,
        value: Node,
        source: TypeId,
    ) -> Result<Option<Help>, CompilerFailure> {
        let Some(stored) = self.stored_in(value) else {
            return Ok(None);
        };
        let mut types = vec![self.widened(source)];
        for &beside in &stored.values {
            self.work.spend(1);
            if beside != value
                && beside.kind(self.ast) != SyntaxKind::SpreadElement
                && let Some(ty) = self.fact_type(beside)
            {
                types.push(self.widened(ty));
            }
        }
        let ty = self.checker.get_union_type(&types);
        match self.filled_array(stored.place, stored.reads, Use::Stores(ty)) {
            Some(filled) => self.repair_of(&filled, Some((value, source))),
            None => Ok(None),
        }
    }

    /// The repair of the array of `filled`, where `stored`, a value of that
    /// type, is what is stored.
    fn repair_of(
        &mut self,
        filled: &FilledArray,
        stored: Option<(Node, TypeId)>,
    ) -> Result<Option<Help>, CompilerFailure> {
        let nested = self.nested_forms(filled.call);
        let (Some(&(outer, _)), Some(&(inner, value))) = (nested.first(), nested.last()) else {
            return Ok(None);
        };
        let (label, form) = if self.is_of_new(outer) {
            (LABEL, "new Array<T>(n).fill(v)")
        } else {
            (CALL_LABEL, "Array<T>(n).fill(v)")
        };
        let label = if self.is_left_unknown(&nested) {
            UNTOLD_LABEL
        } else {
            label
        };
        let note = Help::Note {
            text: format!("{label}, with each type that is stored there later: `{form}`"),
        };
        let element = match self.element_of(filled, &nested, (value, outer), stored) {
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
            label: label.to_owned(),
        }))
    }

    /// Whether the elements of one of the arrays `nested` are `unknown` where
    /// its value is not: that depends on the array itself (`hook_filled_array`).
    fn is_left_unknown(&mut self, nested: &[(Node, Node)]) -> bool {
        nested.iter().any(|&(constructor, value)| {
            let element = self
                .fact_type(constructor.parent(self.ast))
                .and_then(|array| self.element_asked(array));
            let given = self.fact_type(value);
            let mut is_unknown = |ty: Option<TypeId>| {
                ty.is_some_and(|ty| self.checker.ty(ty).flags.intersects(TypeFlags::UNKNOWN))
            };
            is_unknown(element) && !is_unknown(given)
        })
    }

    /// Whether `constructor` is a `new`'s, and not a call's.
    fn is_of_new(&self, constructor: Node) -> bool {
        constructor.parent(self.ast).kind(self.ast) == SyntaxKind::NewExpression
    }

    /// Where `value` is stored: at the assignment's target, or by the array's
    /// method that takes it, itself or as an element of the array literals
    /// around it. Bounded by [`STEPS`].
    fn stored_in(&mut self, value: Node) -> Option<Stored> {
        let ast = self.ast;
        let (mut value, mut reads) = (value, 0_usize);
        let mut values: Option<Vec<Node>> = None;
        for _ in 0..STEPS {
            self.work.spend(1);
            while value.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                value = value.parent(ast);
            }
            let parent = value.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => {
                    values.get_or_insert_with(|| parent.elements(ast).iter().take(SHOWN).collect());
                    value = parent;
                    reads = reads.saturating_add(1);
                }
                SyntaxKind::BinaryExpression
                    if parent.right(ast) == value
                        && matches!(
                            parent.operator_token(ast).kind(ast),
                            SyntaxKind::EqualsToken
                                | SyntaxKind::QuestionQuestionEqualsToken
                                | SyntaxKind::BarBarEqualsToken
                                | SyntaxKind::AmpersandAmpersandEqualsToken
                        ) =>
                {
                    return Some(Stored {
                        place: skip_parentheses(ast, parent.left(ast)),
                        reads,
                        values: values.unwrap_or_default(),
                    });
                }
                SyntaxKind::CallExpression => {
                    let member = skip_parentheses(ast, parent.expression(ast));
                    if member.kind(ast) != SyntaxKind::PropertyAccessExpression {
                        return None;
                    }
                    let name = member.name(ast).text(ast);
                    let (_, first) = STORES.into_iter().find(|&(stores, _)| name == stores)?;
                    let position = parent.arguments(ast).iter().position(|at| at == value)?;
                    let place = member.expression(ast);
                    let ty = self.fact_type(place)?;
                    if position < first
                        || (name == "fill" && position > first)
                        || self.element_asked(ty).is_none()
                    {
                        return None;
                    }
                    // (`fill`'s others are where it starts and ends.)
                    let taken = if name == "fill" { 1 } else { SHOWN };
                    let arguments = || {
                        let arguments = parent.arguments(ast).iter();
                        arguments.skip(first).take(taken).collect()
                    };
                    return Some(Stored {
                        place,
                        reads: reads.saturating_add(1),
                        values: values.unwrap_or_else(arguments),
                    });
                }
                _ => return None,
            }
        }
        None
    }

    /// The array that `value`, used as `used` after `reads` reads of an
    /// element, is or comes from. Bounded by [`STEPS`].
    fn filled_array(&mut self, value: Node, reads: usize, used: Use) -> Option<FilledArray> {
        let ast = self.ast;
        let (mut at, mut reads, mut used) = (value, reads, used);
        for _ in 0..STEPS {
            self.work.spend(1);
            if at.is_nil() {
                return None;
            }
            at = skip_parentheses(ast, at);
            match at.kind(ast) {
                SyntaxKind::NonNullExpression => at = at.expression(ast),
                SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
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
                }
                SyntaxKind::CallExpression => {
                    if self.filled_with_no_type(at).is_some() {
                        return Some(FilledArray {
                            call: at,
                            reads,
                            used,
                        });
                    }
                    // (`Array.from({ length: n }, () => new Array(m).fill(0))`.)
                    at = self.value_of_callback(at)?;
                    match reads.checked_sub(1) {
                        Some(left) => reads = left,
                        None => used = used.of(self.element_asked(used.ty())?),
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

    /// The initializer of the variable, the field or the literal's member
    /// that `read` reads, where nothing else states its type.
    fn inferred_initializer(&mut self, read: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = if read.kind(ast) == SyntaxKind::Identifier {
            self.checker.get_resolved_symbol(read)
        } else {
            self.checker.typed_facts().expression(read)?.symbol?
        };
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return None;
        }
        let is_untyped = match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration => {
                declaration.name(ast).kind(ast) == SyntaxKind::Identifier
                    && declaration.type_(ast).is_nil()
            }
            SyntaxKind::PropertyDeclaration => declaration.type_(ast).is_nil(),
            SyntaxKind::PropertyAssignment => true,
            _ => false,
        };
        is_untyped
            .then(|| declaration.initializer(ast))
            .filter(|initializer| !initializer.is_nil())
    }

    /// The constructor and the value of `call`, where it is a `new
    /// Array(n).fill(v)` or an `Array(n).fill(v)` with no type argument, nor a cast that gives one.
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
        // (A `new` or a call, which alone have type arguments.)
        if crate::filled_length::filled_receiver(self.checker, ast, form).is_none()
            || form.type_arguments(ast).iter().next().is_some()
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

    /// The value of the arrow that `call`, of a function of the prelude's,
    /// makes each element of its array with.
    fn value_of_callback(&mut self, call: Node) -> Option<Node> {
        let ast = self.ast;
        let facts = self.checker.typed_facts().expression(call).copied()?;
        let declaration = self.checker.sig(facts.signature?).declaration;
        if facts.ty.is_nil() || !self.checker.is_prelude_declaration(declaration) {
            return None;
        }
        let callback = skip_parentheses(ast, call.arguments(ast).iter().last()?);
        if callback.kind(ast) != SyntaxKind::ArrowFunction {
            return None;
        }
        let made = skip_parentheses(ast, callback.body(ast));
        let element = self.element_asked(facts.ty)?;
        (self.fact_type(made) == Some(element)).then_some(made)
    }

    /// The element type of the array type `target`.
    fn element_asked(&mut self, target: TypeId) -> Option<TypeId> {
        let array = self.checker.get_non_nullable_type(target);
        self.checker
            .is_array_type(array)
            .then(|| self.checker.get_element_type_of_array_type(array))
            .filter(|element| !element.is_nil())
    }

    /// The type that a variable of no written type has where a value of the
    /// type `ty` initializes it.
    fn widened(&mut self, ty: TypeId) -> TypeId {
        let literal = self.checker.get_widened_literal_type_exported(ty);
        self.checker.get_widened_type_exported(literal)
    }

    /// The element type of `ty` after `reads` reads.
    fn read_of(&mut self, ty: TypeId, reads: usize) -> Option<TypeId> {
        (0..reads).try_fold(ty, |array, _| self.element_asked(array))
    }

    /// The type to write of the innermost elements of `filled`, in the arrays
    /// `nested`, each of the value `value`: that the place asks for, or the
    /// value's own with that of what is stored, where it takes the value.
    /// `at`: where it is written; `stored`: the value stored, and its type.
    fn element_of(
        &mut self,
        filled: &FilledArray,
        nested: &[(Node, Node)],
        (value, at): (Node, Node),
        stored: Option<(Node, TypeId)>,
    ) -> Element {
        let Some(given) = self.fact_type(value) else {
            return Element::Untold;
        };
        let own = self.widened(given);
        let forms = nested.len();
        // The use is of one of the innermost elements, of an array of them,
        // or of a part of the value itself, an array, `past` reads into it.
        let past = filled.reads.saturating_sub(forms);
        let above = forms.saturating_sub(filled.reads);
        let (Some(asked), Some(part)) = (
            self.read_of(filled.used.ty(), above),
            self.read_of(own, past),
        ) else {
            return Element::AnotherError;
        };
        let mut element = match filled.used {
            Use::At(_) => asked,
            Use::Stores(_) => match self.with_stored(part, asked) {
                Some(both) => both,
                None => return Element::Untold,
            },
        };
        // (The elements are of `v`'s type already, but for those that are left
        // `unknown`.)
        if element == part && !self.is_left_unknown(nested) {
            return Element::AnotherError;
        }
        if let Some((node, ty)) = stored {
            // (A value that another place holds too may not go to the wider
            // array: `a[0] = row` of a `row: string[]`.)
            let mut place = element;
            for _ in 0..above {
                place = self.checker.create_array_type(place);
            }
            if self.is_filled_with(node, ty, place) == Some(false) {
                return Element::Untold;
            }
        }
        for _ in 0..past {
            element = self.checker.create_array_type(element);
        }
        match self.is_filled_with(value, given, element) {
            Some(true) if self.is_written_at(element, at) => Element::Told(element),
            Some(true) | None => Element::Untold,
            Some(false) => Element::AnotherError,
        }
    }

    /// The type of what is of the type `own` or of `stored`: of two arrays, an
    /// array of what either's elements are, so that each use of an element
    /// still reads one array. `None` of two object types written out, whose
    /// union takes no write of a member.
    fn with_stored(&mut self, own: TypeId, stored: TypeId) -> Option<TypeId> {
        let (mut own, mut stored, mut arrays) = (own, stored, 0_usize);
        while arrays < STEPS
            && self.checker.is_array_type(own)
            && self.checker.is_array_type(stored)
        {
            own = self.element_asked(own)?;
            stored = self.element_asked(stored)?;
            arrays = arrays.saturating_add(1);
        }
        let mut both = self.checker.get_union_type(&[own, stored]);
        let is_written_out = |hinter: &Self, ty: TypeId| {
            let data = hinter.checker.ty(ty);
            data.object_flags.intersects(ObjectFlags::ANONYMOUS)
        };
        if both != own && is_written_out(self, own) && is_written_out(self, stored) {
            return None;
        }
        for _ in 0..arrays {
            both = self.checker.create_array_type(both);
        }
        Some(both)
    }

    /// Whether an array of `element` takes the `value`, of the type `given`,
    /// that it is filled with; `None` where that tells nothing of the type of
    /// what is stored later, or may take another type there.
    fn is_filled_with(&mut self, value: Node, given: TypeId, element: TypeId) -> Option<bool> {
        if self.checker.is_type_assignable_in_profile(given, element) {
            return Some(true);
        }
        let kind = skip_parentheses(self.ast, value).kind(self.ast);
        let is_literal = matches!(
            kind,
            SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
        );
        // (A literal is held there alone, at whatever type reads it.)
        if is_literal && self.checker.is_read_as_in_profile(given, element) {
            return Some(true);
        }
        // (The place types it: `[0, "a"]` at a tuple.)
        if is_literal && self.work.charge(RELATION) {
            let there = self.checker.type_in_context(value, element);
            if self.checker.is_type_assignable_in_profile(there, element) {
                return Some(true);
            }
        }
        // (So it does a `new` and a generic call: `new Set()` at a
        // `Set<number>`.)
        let is_typed_there =
            is_literal || matches!(kind, SyntaxKind::NewExpression | SyntaxKind::CallExpression);
        let tells_nothing = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NULLABLE;
        let is_untold = is_typed_there || self.checker.ty(given).flags.intersects(tells_nothing);
        (!is_untold).then_some(false)
    }

    /// Whether what the printer writes for `ty` means it at `at`, and the
    /// repair can write it.
    fn is_written_at(&mut self, ty: TypeId, at: Node) -> bool {
        let mut left = SHOWN;
        let unknown = TypeFlags::ANY_OR_UNKNOWN;
        !self.checker.ty(ty).flags.intersects(unknown) && self.is_named_at(ty, at, &mut left)
    }

    /// Whether each name of the type `ty` resolves at `at` to its own symbol.
    /// Not of a function's type, nor of one of `never`. Bounded by `left`, the
    /// parts it still reads.
    fn is_named_at(&mut self, ty: TypeId, at: Node, left: &mut usize) -> bool {
        self.work.spend(1);
        let Some(fewer) = left.checked_sub(1) else {
            return false;
        };
        *left = fewer;
        let data = self.checker.ty(ty);
        let (flags, symbol) = (data.flags, data.symbol);
        if let Some(alias) = data.alias.as_ref().filter(|alias| alias.symbol.is_some()) {
            let (symbol, arguments) = (alias.symbol, alias.type_arguments.clone());
            return self.is_symbol_named_at(symbol, at) && self.are_named_at(&arguments, at, left);
        }
        if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
            return true;
        }
        if flags.intersects(TypeFlags::ENUM_LIKE) {
            // (A member is written by its enum's name.)
            let is_member = symbol.is_some()
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::ENUM_MEMBER);
            let named = if is_member {
                self.checker.sym(symbol).parent
            } else {
                symbol
            };
            return named.is_some() && self.is_symbol_named_at(named, at);
        }
        if flags.intersects(TypeFlags::PRIMITIVE) {
            // (`unique symbol` is no type to write here.)
            return !flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL);
        }
        if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
            let members = self.checker.ty(ty).types().to_vec();
            return self.are_named_at(&members, at, left);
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
            return self.are_named_at(&elements, at, left);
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
            return self.is_symbol_named_at(symbol, at) && self.are_named_at(&arguments, at, left);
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
                self.is_named_at(member, at, left)
            })
    }

    /// Whether [`Self::is_named_at`] holds of each of `types`.
    fn are_named_at(&mut self, types: &[TypeId], at: Node, left: &mut usize) -> bool {
        types.len() <= *left && types.iter().all(|&ty| self.is_named_at(ty, at, left))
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
