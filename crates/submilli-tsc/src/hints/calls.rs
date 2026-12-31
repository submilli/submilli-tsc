//! The hints of a call (TS2554, TS2555, TS2575, TS2556, TS2345, TS2769):
//! the runtime's call arity and argument family (`docs/diagnostics-parity.tsv`).
//!
//! The call is the one the pin reports at: the call or `new` whose
//! argument holds the node (TS2345 at the argument, TS2556 at a spread,
//! TS2769 at the last overload's failing argument or a part of it), whose
//! callee is the node (an arity error at the callee, or at a property
//! access's name), or a `new` or a tagged template that is the node
//! itself; excess arguments are reported over a span no node has
//! (`At::Enclosing`), held by the call. Where an arity error's node is
//! both a call of its own and an outer call's callee or one excess
//! argument, the call is the one whose arity fails by the check's facts
//! (the effective argument count against each signature), none where
//! both do. The signature is the one the check resolved the call to (where
//! no overload matched, the candidate it reported against,
//! `getCandidateForOverloadFailure`), written as declared: a generic
//! signature's own type parameters, not the instance the call inferred,
//! which the pin's message names.

use submilli_front_end::compiler_error::CompilerFailure;

use super::rank::count;
use super::{At, Hinter};
use crate::ast::skip_parentheses;
use crate::diagnostic::{Help, Related};
use crate::prelude::{
    Node, SignatureFlags, SignatureId, SignatureKind, SyntaxKind, TypeFlags, TypeId,
};
use crate::quoting::code;
use crate::sources::text_of;

/// The codes of an argument count (`getArgumentArityError`).
const ARITY_CODES: [i32; 3] = [2554, 2555, 2575];

/// The most overloads a TS2769 or a TS2575 writes.
const OVERLOADS: usize = 8;

/// The most members of the elements of a union's arrays that are written as one
/// type.
const ELEMENTS: u64 = 256;

/// The call a diagnostic is about.
struct Call {
    /// The call or `new` expression.
    node: Node,
    /// The index of the argument the diagnostic is in, if any.
    argument: Option<usize>,
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the call diagnostic `diagnostic` reports at `at`.
    pub(super) fn call(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        at: At,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        self.checker.begin_query();
        let Some(call) = self.find_call(diagnostic, at) else {
            return Ok(Vec::new());
        };
        let callee = callee_of(ast, call.node);
        let name = callee.and_then(|callee| callee_name(ast, callee));
        let is_new = call.node.kind(ast) == SyntaxKind::NewExpression;
        let resolved = self.resolved(call.node);
        // The pin's union of the candidates where several were (its
        // parameters each candidate's types, `never` returned) is no
        // signature a program declares.
        let combined = resolved.is_some_and(|signature| {
            self.checker
                .sig(signature)
                .flags
                .intersects(SignatureFlags::IS_SIGNATURE_CANDIDATE_FOR_OVERLOAD_FAILURE)
        });
        // A callee of a union type is called by the union of its members'
        // signatures (`getUnionSignatures`), which none of them declares:
        // each member's is shown.
        let members = resolved.and_then(|signature| {
            self.checker
                .sig(signature)
                .composite
                .as_ref()
                .filter(|composite| composite.is_union)
                .map(|composite| composite.signatures.clone())
        });
        let mut helps = Vec::new();
        // An arity of written type arguments is measured against the
        // signatures that take them (the pin's candidate may be another).
        let arity =
            ARITY_CODES.contains(&diagnostic.code) && !call.node.type_arguments(ast).is_empty();
        let measured = if arity {
            self.arity_signatures(call.node)
        } else {
            Vec::new()
        };
        // Every overload where none matched, else the one resolved; of
        // a union callee, its members' signatures.
        let (shown, of_members): (Vec<SignatureId>, bool) = if arity {
            (measured.clone(), false)
        } else if combined || matches!(diagnostic.code, 2769 | 2575) {
            self.shown_overloads(call.node)
        } else if let Some(members) = &members {
            if !self.work.charge_each(members.len(), 64) {
                return Ok(Vec::new());
            }
            (members.clone(), true)
        } else {
            (resolved.into_iter().collect(), false)
        };
        let total = shown.len();
        // A `super(…)` call's signatures are instantiated by the `extends`
        // clause, which no inference chose: shown as they are.
        let instantiated = callee.is_some_and(|callee| {
            skip_parentheses(ast, callee).kind(ast) == SyntaxKind::SuperKeyword
        });
        for &signature in shown.iter().take(OVERLOADS) {
            if let Some(help) =
                self.signature_help(signature, name.as_deref(), is_new, instantiated)?
            {
                helps.push(help);
            }
        }
        if total > OVERLOADS {
            helps.push(Help::Note {
                text: format!(
                    "{} more {} are not shown",
                    total.saturating_sub(OVERLOADS),
                    if of_members {
                        "signatures of the union's members"
                    } else {
                        "overloads"
                    }
                ),
            });
        }
        // The placeholders are the one measured signature's, if one.
        let resolved = if arity {
            match measured.as_slice() {
                [only] => Some(*only),
                _ => None,
            }
        } else {
            resolved
        };
        let Some(signature) = resolved else {
            return Ok(helps);
        };
        match diagnostic.code {
            2345 => {
                if let Some(index) = call.argument {
                    // After a spread, the argument's position is not its
                    // parameter's.
                    let spread = call
                        .node
                        .arguments(ast)
                        .iter()
                        .take(index.saturating_add(1))
                        .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement);
                    if !combined && members.is_none() && !spread {
                        helps.extend(self.parameter_note(signature, index, name.as_deref()));
                    }
                    if members.is_some() && !spread {
                        helps.extend(self.union_note(callee, signature, index));
                    }
                    helps.extend(self.argument_diff(
                        call.node,
                        index,
                        diagnostic.submilli_rule.is_some(),
                        related,
                    )?);
                }
            }
            code if ARITY_CODES.contains(&code) => {
                helps.extend(self.missing_arguments(root, &call, signature)?);
            }
            _ => {}
        }
        Ok(helps)
    }

    /// Why an argument of the call of `callee` by the union `signature` of its
    /// members' takes no value (DIA-008): each member's parameter is of
    /// another type, of which no value is both.
    fn union_note(
        &mut self,
        callee: Option<Node>,
        signature: SignatureId,
        index: usize,
    ) -> Option<Help> {
        let ast = self.ast;
        let position = i32::try_from(index).ok()?;
        let parameter = self.checker.get_type_at_position(signature, position);
        if !self
            .checker
            .ty(parameter)
            .flags
            .intersects(TypeFlags::NEVER)
        {
            return None;
        }
        // The union: what the method is read of, else the callee itself.
        let callee = skip_parentheses(ast, callee?);
        let object = matches!(
            callee.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        )
        .then(|| callee.expression(ast));
        let union = [object, Some(callee)]
            .into_iter()
            .flatten()
            .find_map(|node| {
                let ty = self.recorded_type(node)?;
                let ty = self.checker.get_non_nullable_type(ty);
                self.checker
                    .ty(ty)
                    .flags
                    .intersects(TypeFlags::UNION)
                    .then_some((node, ty))
            });
        let (node, ty) = union?;
        let root = crate::ast::get_source_file_of_node(ast, node);
        let value = self
            .short_source(root, node)
            .map_or_else(|| "the value".to_string(), code);
        let shown = self.named_type(ty);
        let repair = match self.array_of_each(ty) {
            Some(array) => format!("declare it as one array of both, {}", code(array)),
            None => "narrow it to one of them first, or declare it by one type that takes both"
                .to_string(),
        };
        Some(Help::Note {
            text: format!(
                "{value} is {shown}: the argument must be one that each of these takes, and no value is (`never`): {repair}"
            ),
        })
    }

    /// The array of the elements of each of the arrays that the union `ty` is
    /// of, as it is written.
    fn array_of_each(&mut self, ty: TypeId) -> Option<String> {
        let parts = self.checker.ty(ty).types().to_vec();
        if !self.facts.charge_each(parts.len(), 64) {
            return None;
        }
        let mut elements = Vec::with_capacity(parts.len());
        let mut members: u64 = 0;
        for part in parts {
            if !self.checker.is_array_type(part) || self.checker.is_readonly_array_type(part) {
                return None;
            }
            let element = self.checker.get_element_type_of_array_type(part);
            members = members.saturating_add(self.union_size(element));
            elements.push(element);
        }
        // (A type of more is not written out.)
        if members > ELEMENTS || !self.facts.charge(members.saturating_mul(8)) {
            return None;
        }
        let element = self.checker.get_union_type(&elements);
        let array = self.checker.create_array_type(element);
        super::repairs::scope::shown_type(self.checker, &mut self.work, array)
    }

    /// The call `diagnostic` reported at `at` is about.
    fn find_call(&mut self, diagnostic: &crate::prelude::Diagnostic, at: At) -> Option<Call> {
        let ast = self.ast;
        let node = match at {
            // Excess arguments: the call that holds them.
            At::Enclosing(node) if is_call(ast, node) => {
                return Some(Call {
                    node,
                    argument: None,
                });
            }
            // A span of no node within a call (an argument's part).
            At::Enclosing(node) | At::Exact(node) => node,
        };
        let outer = self.enclosing_call(node);
        if !ARITY_CODES.contains(&diagnostic.code)
            || !matches!(
                node.kind(ast),
                SyntaxKind::NewExpression | SyntaxKind::TaggedTemplateExpression
            )
        {
            return outer;
        }
        // The pin reports a `new`'s or a tagged template's own arity at
        // itself (`getErrorNodeForCallNode`), and an outer call's at it
        // only where it is that call's callee (a call's arity error) or
        // its one excess argument (too many, over the excess): the call
        // whose arity fails there is the one, and none where both do.
        let own = self.arity_fails(node);
        let outer_here = match &outer {
            Some(outer)
                if outer.node.kind(ast) == SyntaxKind::CallExpression
                    && callee_of(ast, outer.node) == Some(node) =>
            {
                self.arity_fails(outer.node)
            }
            Some(outer) if outer.node.arguments(ast).iter().last() == Some(node) => {
                self.too_many(outer.node)
            }
            _ => false,
        };
        match (own, outer_here) {
            (true, false) => Some(Call {
                node,
                argument: None,
            }),
            (false, true) => outer,
            _ => None,
        }
    }

    /// The nearest call holding `node` in an argument (a tagged
    /// template's in its template) or its callee.
    fn enclosing_call(&mut self, node: Node) -> Option<Call> {
        let ast = self.ast;
        let mut child = node;
        // The child of `child` the walk came through (a template's span).
        let mut below = None;
        loop {
            self.work.spend(1);
            let parent = child.parent(ast);
            if parent.is_nil() || parent.kind(ast) == SyntaxKind::SourceFile {
                return None;
            }
            if is_call(ast, parent) {
                if let Some(index) = argument_index(ast, parent, child, below) {
                    return Some(Call {
                        node: parent,
                        argument: Some(index),
                    });
                }
                if callee_of(ast, parent) == Some(child) {
                    return Some(Call {
                        node: parent,
                        argument: None,
                    });
                }
            }
            below = Some(child);
            child = parent;
        }
    }

    /// The signature the check resolved `call` to, if it recorded one.
    fn resolved(&self, call: Node) -> Option<SignatureId> {
        self.checker
            .typed_facts()
            .expression(call)
            .and_then(|facts| facts.signature)
            .filter(|signature| signature.is_some())
    }

    /// Whether no signature `call` may resolve to takes its arguments'
    /// count (`hasCorrectArity` of each candidate, in the counts
    /// `getArgumentArityError` compares).
    fn arity_fails(&mut self, call: Node) -> bool {
        let count = self.argument_count(call);
        let signatures = self.arity_signatures(call);
        !signatures.is_empty()
            && !signatures
                .into_iter()
                .any(|signature| self.takes(signature, count))
    }

    /// The signatures the pin measures `call`'s arity against
    /// (`resolveCall`'s last case): the callee's, of them only those whose
    /// type parameters take the written type arguments, instantiated with
    /// them (a generic rest takes the count its tuple has).
    fn arity_signatures(&mut self, call: Node) -> Vec<SignatureId> {
        let ast = self.ast;
        // A callee of no signature (not callable) is measured by none:
        // the error signature the check resolves it to takes nothing.
        let signatures = self.overloads(call);
        let written = call.type_arguments(ast).to_vec();
        if written.is_empty() {
            return signatures;
        }
        if !self
            .work
            .charge_each(written.len().saturating_add(signatures.len()), 64)
        {
            return Vec::new();
        }
        let types: Vec<TypeId> = written
            .iter()
            .map(|&node| self.checker.get_type_from_type_node(node))
            .collect();
        let mut fitting = Vec::new();
        for signature in signatures {
            if !self
                .checker
                .has_correct_type_argument_arity(signature, &written)
            {
                continue;
            }
            // The written arguments fit its type parameters: it has some.
            fitting.push(
                self.checker
                    .get_signature_instantiation(signature, &types, &[], 0),
            );
        }
        fitting
    }

    /// Whether `call` passes more arguments than any signature it may
    /// resolve to takes (the pin's error over the excess arguments).
    fn too_many(&mut self, call: Node) -> bool {
        let count = self.argument_count(call);
        let signatures = self.arity_signatures(call);
        !signatures.is_empty()
            && signatures.into_iter().all(|signature| {
                let maximum =
                    usize::try_from(self.checker.get_parameter_count(signature)).unwrap_or(0);
                count > maximum && !self.checker.has_effective_rest_parameter(signature)
            })
    }

    /// Whether `signature` takes `count` arguments.
    fn takes(&mut self, signature: SignatureId, count: usize) -> bool {
        let minimum = usize::try_from(self.checker.get_min_argument_count(signature)).unwrap_or(0);
        let maximum = usize::try_from(self.checker.get_parameter_count(signature)).unwrap_or(0);
        count >= minimum
            && (count <= maximum || self.checker.has_effective_rest_parameter(signature))
    }

    /// The count of `call`'s arguments the check compares with its
    /// parameters (`getEffectiveCallArguments`): a tagged template's
    /// strings and substitutions, a spread tuple's elements.
    fn argument_count(&mut self, call: Node) -> usize {
        let ast = self.ast;
        if call.kind(ast) == SyntaxKind::TaggedTemplateExpression {
            let template = call.template(ast);
            return if template.kind(ast) == SyntaxKind::TemplateExpression {
                template
                    .template_spans(ast)
                    .nodes(ast)
                    .len()
                    .saturating_add(1)
            } else {
                1
            };
        }
        let arguments = call.arguments(ast);
        if !arguments
            .iter()
            .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
        {
            return arguments.len();
        }
        let effective = self.checker.get_effective_call_arguments(call).len();
        self.work.spend(count(effective));
        effective
    }

    /// The signatures `call`'s callee may be called by, as the check
    /// recorded its type (its construct signatures for `new`), or those
    /// of the base constructor for `super(…)`.
    fn overloads(&mut self, call: Node) -> Vec<SignatureId> {
        let ast = self.ast;
        let Some(callee) = callee_of(ast, call) else {
            return Vec::new();
        };
        if skip_parentheses(ast, callee).kind(ast) == SyntaxKind::SuperKeyword {
            return self.base_constructors(call);
        }
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(callee)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
        else {
            return Vec::new();
        };
        let apparent = self.checker.get_apparent_type(ty);
        let kind = if call.kind(ast) == SyntaxKind::NewExpression {
            SignatureKind::CONSTRUCT
        } else {
            SignatureKind::CALL
        };
        let signatures = self.checker.get_signatures_of_type(apparent, kind).to_vec();
        if !self.work.charge_each(signatures.len(), 64) {
            return Vec::new();
        }
        signatures
    }

    /// The overloads shown for `call`: of a callee of a union type, each
    /// member's signatures (the union's are none a program declares),
    /// else [`Self::overloads`]; and whether they are a union's members'.
    fn shown_overloads(&mut self, call: Node) -> (Vec<SignatureId>, bool) {
        let ast = self.ast;
        let callee = callee_of(ast, call)
            .filter(|callee| skip_parentheses(ast, *callee).kind(ast) != SyntaxKind::SuperKeyword);
        let recorded = callee.and_then(|callee| {
            self.checker
                .typed_facts()
                .expression(callee)
                .map(|facts| facts.ty)
                .filter(|ty| !ty.is_nil())
        });
        let Some(ty) = recorded else {
            return (self.overloads(call), false);
        };
        let apparent = self.checker.get_apparent_type(ty);
        if !self.checker.ty(apparent).flags.intersects(TypeFlags::UNION) {
            return (self.overloads(call), false);
        }
        let members = self.checker.ty(apparent).types().to_vec();
        if !self.work.charge_each(members.len(), 64) {
            return (Vec::new(), true);
        }
        let kind = if call.kind(ast) == SyntaxKind::NewExpression {
            SignatureKind::CONSTRUCT
        } else {
            SignatureKind::CALL
        };
        let mut shown = Vec::new();
        for member in members {
            let apparent = self.checker.get_apparent_type(member);
            let signatures = self.checker.get_signatures_of_type(apparent, kind).to_vec();
            if !self.work.charge_each(signatures.len(), 64) {
                return (Vec::new(), true);
            }
            shown.extend(signatures);
        }
        (shown, true)
    }

    /// The signatures a `super(…)` call `call` may resolve to, as the
    /// pin finds them (`resolveCallExpression`, which records no type of
    /// the `super`): the base constructor's construct signatures,
    /// instantiated with the `extends` clause's type arguments.
    fn base_constructors(&mut self, call: Node) -> Vec<SignatureId> {
        let ast = self.ast;
        let class = crate::ast::get_containing_class(ast, call);
        if class.is_nil() {
            return Vec::new();
        }
        let base = crate::ast::get_class_extends_heritage_element(ast, class);
        let symbol = self.checker.get_symbol_of_declaration(class);
        if base.is_nil() || symbol.is_nil() {
            return Vec::new();
        }
        let class_type = self.checker.get_declared_type_of_symbol(symbol);
        let constructor = self.checker.get_base_constructor_type_of_class(class_type);
        if constructor.is_nil() {
            return Vec::new();
        }
        let arguments = base.type_arguments(ast).to_vec();
        let signatures = self
            .checker
            .get_instantiated_constructors_for_type_arguments(constructor, &arguments, base);
        if !self.work.charge_each(signatures.len(), 64) {
            return Vec::new();
        }
        signatures
    }

    /// The signature help of `signature`: the callee's name and the
    /// signature as declared (as it is where `instantiated`), after its
    /// declaration's doc summary.
    fn signature_help(
        &mut self,
        signature: SignatureId,
        name: Option<&str>,
        is_new: bool,
        instantiated: bool,
    ) -> Result<Option<Help>, CompilerFailure> {
        let declared = if instantiated {
            signature
        } else {
            self.declared_signature(signature)
        };
        // An optional call's signature (`f?.(…)`) returns `| undefined`
        // past the declared type (`getOptionalCallSignature`); its clone
        // drops the chain's flags.
        let declared = if self
            .checker
            .sig(declared)
            .flags
            .intersects(SignatureFlags::CALL_CHAIN_FLAGS)
        {
            self.work.spend(64);
            self.checker.clone_signature(declared)
        } else {
            declared
        };
        let Some(written) = self.written_signature(declared) else {
            return Ok(None);
        };
        // A construct signature is written `new (…): T`.
        let written = written.strip_prefix("new ").unwrap_or(&written);
        let text = match (is_new, name) {
            (true, Some(name)) => format!("new {name}{written}"),
            (true, None) => format!("new {written}"),
            (false, Some(name)) => format!("{name}{written}"),
            (false, None) => written.to_string(),
        };
        let declaration = self.checker.sig(declared).declaration;
        let doc = if declaration.is_nil() {
            None
        } else {
            self.declaration_summary(documented(self.ast, declaration))?
        };
        Ok(Some(Help::Signature { text, doc }))
    }

    /// `signature` as declared: the generic signature an instantiation
    /// the call inferred came from, else itself (a method of an instance
    /// keeps the instance's types, which no inference chose).
    fn declared_signature(&self, signature: SignatureId) -> SignatureId {
        let data = self.checker.sig(signature);
        let target = data.target;
        if data.type_parameters.is_empty()
            && target.is_some()
            && !self.checker.sig(target).type_parameters.is_empty()
        {
            target
        } else {
            signature
        }
    }

    /// The note naming the parameter the argument `index` is passed to.
    fn parameter_note(
        &mut self,
        signature: SignatureId,
        index: usize,
        callee: Option<&str>,
    ) -> Option<Help> {
        let parameters = self.checker.sig(signature).parameters.clone();
        let rest = self.checker.has_effective_rest_parameter(signature);
        let (parameter, is_rest) = match parameters.get(index) {
            Some(&parameter) => (
                parameter,
                rest && index.saturating_add(1) == parameters.len(),
            ),
            // A signature of a rest parameter has a last one.
            None if rest => (*parameters.last()?, true),
            None => return None,
        };
        // A rest of a tuple type is shown as its elements, which the
        // parameter's name is not (of a fixed tuple, no effective rest).
        let declared_rest = self
            .checker
            .sig(signature)
            .flags
            .intersects(SignatureFlags::HAS_REST_PARAMETER)
            && index.saturating_add(1) >= parameters.len();
        if declared_rest {
            let ty = self.checker.get_type_of_symbol(parameter);
            if self.checker.is_tuple_type(ty) {
                return None;
            }
        }
        // A binding pattern's parameter has no name a program writes.
        if self.checker.sym(parameter).name.is_internal()
            || written_name(self.ast, self.checker.sym(parameter).value_declaration).is_none()
        {
            return None;
        }
        let name = text_of(self.ast.names.text(&self.checker.sym(parameter).name));
        let which = if is_rest {
            format!("the rest parameter `{name}`")
        } else {
            format!("parameter `{name}`")
        };
        let of = callee
            .map(|callee| format!(" of `{callee}`"))
            .unwrap_or_default();
        Some(Help::Note {
            text: format!("this argument is passed to {which}{of}"),
        })
    }

    /// The field-level difference of the argument `index` of `call` and
    /// the parameter type it was checked against.
    fn argument_diff(
        &mut self,
        call: Node,
        index: usize,
        of_row: bool,
        related: &mut Vec<Related>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let arguments = call.arguments(self.ast);
        if index >= arguments.len() {
            return Ok(Vec::new());
        }
        let argument = arguments.get(index);
        let Some(checked) = self.checked_against(argument) else {
            return Ok(Vec::new());
        };
        if let Some(note) = self.match_array_note(&checked) {
            return Ok(vec![note]);
        }
        let Some(diff) = self.field_diff(checked.source, checked.target) else {
            if of_row {
                return Ok(Vec::new());
            }
            let root = crate::ast::get_source_file_of_node(self.ast, argument);
            return self.conversions(root, &checked);
        };
        related.extend(self.expected_declaration(checked.target)?);
        Ok(vec![diff])
    }

    /// For too few arguments, a rewrite adding a placeholder for each
    /// missing required parameter, named after it (`greet(u)` →
    /// `greet(u, loud)`); none where a missing one has no name a program
    /// can write (a binding pattern) or the call has no argument list to
    /// write into (a tagged template).
    fn missing_arguments(
        &mut self,
        root: Node,
        call: &Call,
        signature: SignatureId,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        if !matches!(
            call.node.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return Ok(None);
        }
        let list = call.node.argument_list(ast);
        let listed = call.node.arguments(ast).len();
        let got = self.argument_count(call.node);
        let minimum = usize::try_from(self.checker.get_min_argument_count(signature)).unwrap_or(0);
        if got >= minimum {
            return Ok(None);
        }
        let parameters = self.checker.sig(signature).parameters.clone();
        let mut names = Vec::new();
        for &parameter in parameters.get(got..minimum).unwrap_or(&[]) {
            let declaration = self.checker.sym(parameter).value_declaration;
            // A rest parameter takes its elements, not one value by its
            // name.
            if !declaration.is_nil()
                && declaration.kind(ast) == SyntaxKind::Parameter
                && declaration.dot_dot_dot_token(ast).is_some()
            {
                return Ok(None);
            }
            let Some(written) = written_name(ast, declaration) else {
                return Ok(None);
            };
            names.push(text_of(written.text(ast)));
        }
        if names.is_empty() {
            return Ok(None);
        }
        let joined = names.join(", ");
        self.work.spend(count(joined.len()));
        let (position, replacement) = if list.is_nil() {
            // `new C` of no parentheses.
            (call.node.end(ast), format!("({joined})"))
        } else if listed == 0 {
            (list.end(ast), joined)
        } else if list.has_trailing_comma(ast) {
            (list.end(ast), format!(" {joined}"))
        } else {
            (list.end(ast), format!(", {joined}"))
        };
        let span = self.files.span(root, position, position)?;
        let label = if names.len() == 1 {
            "add the missing argument, a placeholder named after its parameter"
        } else {
            "add the missing arguments, placeholders named after their parameters"
        };
        Ok(Some(Help::Rewrite {
            span,
            replacement,
            label: label.to_string(),
        }))
    }
}

/// Whether `node` is a call this family hints: a call, a `new`, a tagged
/// template.
fn is_call(ast: &crate::ast::Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression
    )
}

/// The callee of the call `call`: a call's or `new`'s expression, a
/// tagged template's tag.
fn callee_of(ast: &crate::ast::Ast, call: Node) -> Option<Node> {
    let callee = match call.kind(ast) {
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => call.expression(ast),
        SyntaxKind::TaggedTemplateExpression => call.tag(ast),
        _ => return None,
    };
    (!callee.is_nil()).then_some(callee)
}

/// The index of `child` among the arguments of `call`: of a tagged
/// template, its template (`child`) holds them, the strings first, then
/// each substitution, `below` the span the walk came through.
fn argument_index(
    ast: &crate::ast::Ast,
    call: Node,
    child: Node,
    below: Option<Node>,
) -> Option<usize> {
    match call.kind(ast) {
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => call
            .arguments(ast)
            .iter()
            .position(|argument| argument == child),
        SyntaxKind::TaggedTemplateExpression if call.template(ast) == child => {
            // The strings are the first argument (the template itself, of
            // no span below it).
            let Some(below) = below.filter(|_| child.kind(ast) == SyntaxKind::TemplateExpression)
            else {
                return Some(0);
            };
            let span = child
                .template_spans(ast)
                .nodes(ast)
                .iter()
                .position(|span| span == below)?;
            span.checked_add(1)
        }
        _ => None,
    }
}

/// The name a program calls `callee` by: a name, a property access's
/// name, an element access's literal key, `super`.
fn callee_name(ast: &crate::ast::Ast, callee: Node) -> Option<String> {
    let callee = skip_parentheses(ast, callee);
    match callee.kind(ast) {
        SyntaxKind::Identifier => Some(text_of(callee.text(ast))),
        SyntaxKind::PropertyAccessExpression => Some(text_of(callee.name(ast).text(ast))),
        SyntaxKind::ElementAccessExpression => {
            let key = callee.argument_expression(ast);
            (!key.is_nil()
                && matches!(
                    key.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                ))
            .then(|| super::shown_name(&text_of(key.text(ast))))
        }
        SyntaxKind::SuperKeyword => Some("super".to_string()),
        _ => None,
    }
}

/// The identifier `declaration` (of a parameter) is named by, if it has
/// one: none for a binding pattern, or a declaration of no name.
fn written_name(ast: &crate::ast::Ast, declaration: Node) -> Option<Node> {
    if declaration.is_nil() {
        return None;
    }
    let name = declaration.name(ast);
    (!name.is_nil() && name.kind(ast) == SyntaxKind::Identifier).then_some(name)
}

/// The node whose documentation comment documents `declaration`: a
/// function expression's or an arrow function's, the variable statement
/// that declares it alone (`/** … */ const f = () => …`).
fn documented(ast: &crate::ast::Ast, declaration: Node) -> Node {
    if !matches!(
        declaration.kind(ast),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
    ) {
        return declaration;
    }
    let variable = declaration.parent(ast);
    if variable.kind(ast) != SyntaxKind::VariableDeclaration
        || variable.initializer(ast) != declaration
    {
        return declaration;
    }
    let list = variable.parent(ast);
    let statement = list.parent(ast);
    if statement.kind(ast) == SyntaxKind::VariableStatement
        && list.declarations(ast).nodes(ast).len() == 1
    {
        statement
    } else {
        declaration
    }
}
