//! The checker's types the lowering expresses: `number`, `string`,
//! `boolean` and their literal types, `void`, and the types of functions
//! over these (one call signature, no type parameters, every parameter
//! required, no rest, no predicate) (D-154); and, for what a script reaches
//! in the global scope (INT-014, D-177), `unknown`, a type parameter of a
//! function of the script, and an interface of the global scope whose
//! runtime test the lowering builds (`interfaces`). Any other type is an
//! STC0025 error at the node whose type it is; INT-005 lowers the rest.

use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::compiler_limits::{MAX_TYPE_DEPTH, MAX_TYPE_NODES};
use submilli_tsc_contract::type_size::{TypeTooLarge, measure};
use submilli_tsc_contract::types::LiteralF64;
use submilli_tsc_contract::{Span, Type};

use super::script::{Lowerer, Step, Stop};
use crate::prelude::{
    LiteralValue, Node, ObjectFlags, SignatureKind, SyntaxKind, TypeData, TypeFlags, TypeId,
    TypePredicateId,
};

/// A lowered type, `None` outside the subset, or a type limit.
type Lowered = Result<Option<Type>, TypeLimit>;

/// The lowering's own budget on the type parts it builds and copies
/// (D-160): every expression, declaration, binding and runtime test keeps
/// a copy of its type, so a large type used in many places is copied as
/// often. Each part copied counts, kept or not: a node, a part per
/// `BYTES_PER_PART` bytes of the text a node holds (a string literal, a
/// name) and `FIELD_PARTS` per field of an object type; and so does each
/// name or string of a declaration that the lowering copies into the tree
/// (`charge_text`), each node the lowering makes that the script did
/// not write (`SPLICED_NODE_PARTS`), and each walk of a symbol's list of
/// declarations (`LISTED_DECLARATIONS_PER_PART`). So the budget bounds
/// what the lowering holds, and the declarations it walks, beyond the
/// script's own size: at the limit, about 330 MB
/// resident for the first lowering's types, 260 to 370 MB for a
/// declaration's object types of 100 to 30,000 fields, and 270 to 370 MB
/// for the defaults a call splices (300 to 100,000 defaults of one
/// function; measured, see the work items of INT-004 and INT-014), far
/// above an ordinary script's. The nodes a script writes
/// itself count a part each for their types, and are as many as its size
/// allows (I-092).
pub(super) const MAX_COPIED_TYPE_PARTS: u64 = 1 << 22;

/// The bytes of a text counted as one part.
const BYTES_PER_PART: usize = 32;

/// The parts a field of an object type counts beside its type's: its
/// entry in the type's map.
const FIELD_PARTS: u64 = 2;

/// The parts a node counts that the lowering makes for a call and the
/// script did not write (an omitted argument's default, the array of a
/// rest parameter), beside its type's: a declaration can name thousands of
/// defaults that a call of a few bytes leaves out, so the script's size
/// does not bound these nodes. A node of the tree is 512 bytes, and a part
/// stands for about 80 at the limit.
const SPLICED_NODE_PARTS: u64 = 8;

/// The declarations of a symbol's list counted as one part where the
/// lowering walks the list (`declared`): a walk reads a declaration in a
/// few nanoseconds and holds nothing, where a part stands for about 80
/// bytes copied. The lists that symbols share are walked once each, so
/// they cost what the program's own declarations are; a list the checker
/// builds anew for each use is walked at each, and the script's size does
/// not bound those walks.
const LISTED_DECLARATIONS_PER_PART: usize = 8;

/// What a copy of `ty` costs the budget (see [`MAX_COPIED_TYPE_PARTS`]).
/// Iterative.
pub(super) fn copy_parts(ty: &Type) -> u64 {
    let mut parts = 0u64;
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        parts = parts
            .saturating_add(1)
            .saturating_add(text_parts(own_text_bytes(ty)));
        if let Type::Object { fields, .. } = ty {
            let fields = u64::try_from(fields.len()).unwrap_or(u64::MAX);
            parts = parts.saturating_add(fields.saturating_mul(FIELD_PARTS));
        }
        submilli_tsc_contract::type_size::for_each_child(ty, |child| pending.push(child));
    }
    parts
}

/// The parts a copy of a text of `bytes` bytes costs the budget.
fn text_parts(bytes: usize) -> u64 {
    u64::try_from(bytes / BYTES_PER_PART).unwrap_or(u64::MAX)
}

/// The bytes of the texts the node `ty` holds itself, which a copy of it
/// copies: a literal's text, a name, an object's field names.
fn own_text_bytes(ty: &Type) -> usize {
    let total = |texts: &mut dyn Iterator<Item = usize>| {
        texts.fold(0usize, |total, bytes| total.saturating_add(bytes))
    };
    match ty {
        Type::StringLiteral(text) | Type::BigIntLiteral(text) | Type::TypeVar(text) => text.len(),
        Type::GenericParam { name, .. } => name.len(),
        Type::TemplateLiteral { parts, .. } => total(&mut parts.iter().map(String::len)),
        Type::Object { fields, .. } => total(&mut fields.keys().map(String::len)),
        Type::InterfaceRef {
            mangled,
            package,
            name,
            ..
        }
        | Type::ClassRef {
            mangled,
            package,
            name,
            ..
        }
        | Type::NumberEnum {
            mangled,
            package,
            name,
            ..
        }
        | Type::StringEnum {
            mangled,
            package,
            name,
            ..
        }
        | Type::Alias {
            mangled,
            package,
            name,
            ..
        }
        | Type::AliasRef {
            mangled,
            package,
            name,
            ..
        } => total(&mut [mangled.as_str().len(), package.0.len(), name.len()].into_iter()),
        Type::Number
        | Type::NumberLiteral(_)
        | Type::BigInt
        | Type::String
        | Type::Uint8Array
        | Type::Boolean
        | Type::BooleanLiteral(_)
        | Type::Null
        | Type::Undefined
        | Type::Void
        | Type::Unknown
        | Type::Function { .. }
        | Type::Array(_)
        | Type::Tuple(_)
        | Type::Readonly(_)
        | Type::Error
        | Type::Never
        | Type::Refined { .. }
        | Type::Union(_)
        | Type::NonPrimitive
        | Type::KeyOf(_)
        | Type::IndexedAccess { .. } => 0,
    }
}

/// What an object type is to the interfaces of the global scope
/// (`Lowerer::lower_interface_type`).
enum InterfaceType {
    /// An interface the lowering expresses, as the contract refers to it.
    Expressed(Type),
    /// An interface of the global scope, or an instantiation of one, that
    /// the lowering does not express.
    Outside,
    /// No interface of the global scope.
    Other,
}

/// Which type limit a type met.
#[derive(Clone, Copy, Debug)]
pub(super) enum TypeLimit {
    /// A limit of the contract's types (`type_size`: nodes, depth), which
    /// bounds the lowering's own walks of a type and those of its
    /// runtime tests and of the validator.
    Size(TypeTooLarge),
    /// The lowering's budget on copied parts (`MAX_COPIED_TYPE_PARTS`).
    Copies,
}

impl From<TypeTooLarge> for TypeLimit {
    fn from(exceeded: TypeTooLarge) -> Self {
        TypeLimit::Size(exceeded)
    }
}

impl TypeLimit {
    /// The failure at `span`.
    pub(super) fn into_failure(self, span: Option<Span>) -> CompilerFailure {
        match self {
            TypeLimit::Size(exceeded) => exceeded.into_failure(CompilerStage::Infer, span),
            TypeLimit::Copies => CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span,
                message: format!(
                    "lowering copies more than the compiler limit of {MAX_COPIED_TYPE_PARTS} type parts"
                ),
                help: vec![
                    "every expression and declaration carries a copy of its type: use a large type in fewer places, or declare it as an `interface`".into(),
                ],
            },
        }
    }
}

impl Lowerer<'_, '_> {
    /// `t` lowered, or the STC0025 error of its type at `node`, or the type
    /// limit it meets there.
    pub(super) fn lower_type_at(&mut self, t: TypeId, node: Node) -> Step<Type> {
        self.lower_annotated_type_at(t, node, None)
    }

    /// [`lower_type_at`](Self::lower_type_at) of the type of the
    /// declaration `node`, located (its refusal or its type limit) at
    /// `annotation` when it has one, where the type is written, at `node`
    /// otherwise.
    pub(super) fn lower_annotated_type_at(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Step<Type> {
        // A type the subset lacks is located where it is written.
        let at = annotation.unwrap_or(node);
        match self.lower_type(t) {
            Ok(Some(lowered)) => Ok(lowered),
            Ok(None) => Err(self.refuse_type(at, t)),
            Err(exceeded) => {
                let span = self.span(at)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// `t` lowered, once per type: a later use copies it, charged to the
    /// work allowance.
    pub(super) fn lower_type(&mut self, t: TypeId) -> Lowered {
        let mut nodes = 0;
        let mut active = Vec::new();
        let lowered = self.lower_type_within(t, 1, &mut nodes, &mut active)?;
        Ok(lowered)
    }

    /// `t` lowered as a part at `depth` (the root at 1) of a type that has
    /// `nodes` nodes so far, inside the function types `active`. The
    /// contract's limits hold, `MAX_TYPE_NODES` nodes and `MAX_TYPE_DEPTH` levels, and
    /// every part built or copied counts to `MAX_COPIED_TYPE_PARTS`; so the
    /// checker's shared types cannot make the copy grow past them (`typeof f` of a function of two `typeof g`
    /// parameters doubles at each level). A recursive type
    /// (`type F = () => F`) is outside the subset (INT-005 lowers its
    /// back-edge).
    fn lower_type_within(
        &mut self,
        t: TypeId,
        depth: u32,
        nodes: &mut u64,
        active: &mut Vec<TypeId>,
    ) -> Lowered {
        // The recursion's bound: past it the descent has only `MAX_TYPE_NODES`
        // to stop it; the memo's own check meets a copy placed too deep.
        if depth > MAX_TYPE_DEPTH {
            return Err(TypeTooLarge::Depth.into());
        }
        let remaining = MAX_TYPE_NODES.saturating_sub(*nodes);
        let remaining_depth = MAX_TYPE_DEPTH.saturating_sub(depth.saturating_sub(1));
        let memo = match self.lowered_types.get(&t) {
            Some(None) => return Ok(None),
            // Measured before it is copied.
            Some(Some(memo)) => Some(measure(memo, remaining, remaining_depth)?),
            None => None,
        };
        if let Some(extent) = memo {
            if depth.saturating_sub(1).saturating_add(extent.depth) > MAX_TYPE_DEPTH {
                return Err(TypeTooLarge::Depth.into());
            }
            self.charge_nodes(nodes, extent.nodes)?;
            let copy = self.lowered_types.get(&t).cloned().flatten();
            if let Some(copy) = &copy {
                self.charge_parts(copy_parts(copy))?;
            }
            return Ok(copy);
        }
        if active.contains(&t) {
            return Ok(None);
        }
        self.charge_nodes(nodes, 1)?;
        let lowered = self.lower_type_kind(t, depth, nodes, active)?;
        // The memo keeps a copy.
        if let Some(lowered) = &lowered {
            self.charge_parts(copy_parts(lowered))?;
        }
        self.lowered_types.insert(t, lowered.clone());
        Ok(lowered)
    }

    /// One more `count` nodes of the type being lowered, against its limit
    /// (the copies it makes count to the budget where they are made).
    fn charge_nodes(&mut self, nodes: &mut u64, count: u64) -> Result<(), TypeLimit> {
        *nodes = nodes.saturating_add(count);
        if *nodes > MAX_TYPE_NODES {
            return Err(TypeTooLarge::Nodes.into());
        }
        Ok(())
    }

    /// `count` more parts against `MAX_COPIED_TYPE_PARTS`.
    fn charge_parts(&mut self, count: u64) -> Result<(), TypeLimit> {
        self.copied_type_parts = self.copied_type_parts.saturating_add(count);
        if self.copied_type_parts > MAX_COPIED_TYPE_PARTS {
            Err(TypeLimit::Copies)
        } else {
            Ok(())
        }
    }

    fn lower_type_kind(
        &mut self,
        t: TypeId,
        depth: u32,
        nodes: &mut u64,
        active: &mut Vec<TypeId>,
    ) -> Lowered {
        let flags = self.checker.ty(t).flags;
        if flags.intersects(TypeFlags::ENUM_LIKE) {
            return Ok(None);
        }
        if flags.intersects(TypeFlags::BOOLEAN) {
            return Ok(Some(Type::Boolean));
        }
        if flags.intersects(TypeFlags::NUMBER) {
            return Ok(Some(Type::Number));
        }
        if flags.intersects(TypeFlags::STRING) {
            return Ok(Some(Type::String));
        }
        if flags.intersects(TypeFlags::VOID) {
            return Ok(Some(Type::Void));
        }
        if flags.intersects(TypeFlags::UNKNOWN) {
            return Ok(Some(Type::Unknown));
        }
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return Ok(self.lower_type_parameter(t));
        }
        if flags.intersects(TypeFlags::LITERAL) {
            return Ok(self.lower_literal_type(t));
        }
        if flags.intersects(TypeFlags::OBJECT) {
            match self.lower_interface_type(t)? {
                InterfaceType::Expressed(interface) => return Ok(Some(interface)),
                InterfaceType::Outside => return Ok(None),
                InterfaceType::Other => {}
            }
            active.push(t);
            let lowered = self.lower_function_type(t, depth, nodes, active);
            active.pop();
            return lowered;
        }
        Ok(None)
    }

    /// A copy of `ty` the lowering makes at `span` (an expression's, a
    /// statement's, a binding's, a parameter's or a runtime test's),
    /// against `MAX_COPIED_TYPE_PARTS`.
    pub(super) fn charge_copy(&mut self, ty: &Type, span: Span) -> Step<()> {
        self.charge_parts(copy_parts(ty))
            .map_err(|exceeded| Stop::Failed(exceeded.into_failure(Some(span))))
    }

    /// A copy the lowering makes at `span` of `text`, a name or a string
    /// of a declaration (a mangled name, a default argument's string),
    /// against `MAX_COPIED_TYPE_PARTS`: the script does not spell it, so
    /// the script's size does not bound its copies.
    pub(super) fn charge_text(&mut self, text: &str, span: Span) -> Step<()> {
        self.charge_parts(text_parts(text.len()))
            .map_err(|exceeded| Stop::Failed(exceeded.into_failure(Some(span))))
    }

    /// A node the lowering makes at `span` that the script did not write
    /// (`SPLICED_NODE_PARTS`), against `MAX_COPIED_TYPE_PARTS`.
    pub(super) fn charge_spliced_node(&mut self, span: Span) -> Step<()> {
        self.charge_parts(SPLICED_NODE_PARTS)
            .map_err(|exceeded| Stop::Failed(exceeded.into_failure(Some(span))))
    }

    /// [`charge_copy`](Self::charge_copy) outside a step.
    pub(super) fn charge_copy_or_fail(
        &mut self,
        ty: &Type,
        span: Span,
    ) -> Result<(), CompilerFailure> {
        self.charge_parts(copy_parts(ty))
            .map_err(|exceeded| exceeded.into_failure(Some(span)))
    }

    /// A walk of a symbol's list of `declarations` declarations
    /// (`LISTED_DECLARATIONS_PER_PART`), against `MAX_COPIED_TYPE_PARTS`.
    pub(super) fn charge_listed_declarations(
        &mut self,
        declarations: usize,
    ) -> Result<(), TypeLimit> {
        let parts = declarations / LISTED_DECLARATIONS_PER_PART;
        self.charge_parts(u64::try_from(parts).unwrap_or(u64::MAX))
    }

    /// `count` more parts the lowering copies for a type's runtime test or
    /// an interface's, against `MAX_COPIED_TYPE_PARTS`.
    pub(super) fn charge_test_parts(&mut self, count: u64) -> Result<(), TypeLimit> {
        self.charge_parts(count)
    }

    /// A type parameter of a function of the script, by its name: the
    /// contract's signature form, which the back end's erased slot holds.
    /// Any other type parameter (a `this` type, one of a declaration the
    /// script does not lower) is outside the subset.
    fn lower_type_parameter(&self, t: TypeId) -> Option<Type> {
        let ast = self.ast;
        let symbol = self.checker.ty(t).symbol;
        if symbol.is_nil() {
            return None;
        }
        let declaration = *self.checker.sym(symbol).declarations.first()?;
        let function = declaration.parent(ast);
        // A defence: no other type parameter reaches a type of the subset.
        // A generic function type, a generic interface and a declaration
        // the script does not lower are refused before their type
        // parameters are met.
        let of_script_function = declaration.kind(ast) == SyntaxKind::TypeParameter
            && function.kind(ast) == SyntaxKind::FunctionDeclaration
            && function.parent(ast) == self.root;
        of_script_function
            .then(|| Type::TypeVar(crate::sources::text_of(declaration.name(ast).text(ast))))
    }

    /// The interface of the global scope that `t` is, when the lowering
    /// expresses it (`interfaces`): the contract's reference to it by its
    /// mangled name.
    ///
    /// `t` is the interface when it is the declared type of an interface's
    /// symbol. A symbol may name a value too (a function and an interface
    /// of one name): the type of that value (`typeof f`) has the symbol and
    /// is no interface. An instantiation of a generic interface (`G<1>`)
    /// has the symbol and is another type at each use: it is outside the
    /// subset (INT-005), decided here, before anything is asked by the
    /// interface's name or of its members.
    fn lower_interface_type(&mut self, t: TypeId) -> Result<InterfaceType, TypeLimit> {
        let ty = self.checker.ty(t);
        let symbol = ty.symbol;
        let declared_form = ty
            .object_flags
            .intersects(ObjectFlags::INTERFACE | ObjectFlags::REFERENCE);
        if symbol.is_nil() || !declared_form {
            return Ok(InterfaceType::Other);
        }
        let Some((interface, package)) = self.interface_of(symbol)? else {
            return Ok(InterfaceType::Other);
        };
        if self.checker.get_declared_type_of_symbol(symbol) != t {
            return Ok(InterfaceType::Outside);
        }
        if self.interface_test(interface, package)?.is_none() {
            return Ok(InterfaceType::Outside);
        }
        Ok(InterfaceType::Expressed(Type::InterfaceRef {
            mangled: interface.mangled_name.clone(),
            package: submilli_tsc_contract::Package(package.to_string()),
            name: interface.name.clone(),
            args: Vec::new(),
        }))
    }

    /// A number, string or boolean literal type.
    fn lower_literal_type(&self, t: TypeId) -> Option<Type> {
        let TypeData::Literal(literal) = &self.checker.ty(t).data else {
            return None;
        };
        match literal.value.as_ref()? {
            LiteralValue::Number(number) => {
                // A defence: the contract's literal types compare by bits, and
                // the pin already types `-0` as `0`
                // (`a_negative_zero_literal_type_is_zeros`).
                let canonical = if number.0 == 0.0 { 0.0 } else { number.0 };
                Some(Type::NumberLiteral(LiteralF64(canonical)))
            }
            LiteralValue::String(value) => {
                Some(Type::StringLiteral(crate::sources::literal_text(value)))
            }
            LiteralValue::Bool(value) => Some(Type::BooleanLiteral(*value)),
            LiteralValue::PseudoBigInt(_) => None,
        }
    }

    /// The type of a function: an object type of one call signature and
    /// nothing else.
    fn lower_function_type(
        &mut self,
        t: TypeId,
        depth: u32,
        nodes: &mut u64,
        active: &mut Vec<TypeId>,
    ) -> Lowered {
        if !self.checker.get_properties_of_type(t).is_empty()
            || !self.checker.get_index_infos_of_type(t).is_empty()
            || !self
                .checker
                .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
                .is_empty()
        {
            return Ok(None);
        }
        let signatures = self.checker.get_signatures_of_type(t, SignatureKind::CALL);
        let [signature] = &*signatures else {
            return Ok(None);
        };
        let signature = *signature;
        let data = self.checker.sig(signature);
        let parameters = data.parameters.clone();
        if !data.type_parameters.is_empty()
            || data.this_parameter.is_some()
            // A defence: a rest or optional parameter's type (a tuple, a
            // `| undefined`) is refused first.
            || self.checker.signature_has_rest_parameter(signature)
            || usize::try_from(self.checker.get_min_argument_count(signature)).ok()
                != Some(parameters.len())
            || self.checker.get_type_predicate_of_signature(signature) != TypePredicateId::NIL
        {
            return Ok(None);
        }
        let mut params = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let ty = self.checker.get_type_of_parameter(parameter);
            let Some(param) = self.lower_type_within(ty, depth.saturating_add(1), nodes, active)?
            else {
                return Ok(None);
            };
            params.push(param);
        }
        let ret = self.checker.get_return_type_of_signature(signature);
        let Some(ret) = self.lower_type_within(ret, depth.saturating_add(1), nodes, active)? else {
            return Ok(None);
        };
        Ok(Some(Type::Function {
            params,
            optional: 0,
            ret: Box::new(ret),
            predicate: None,
            has_rest: false,
        }))
    }
}
