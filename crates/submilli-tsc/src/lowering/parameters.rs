//! Parameters a call may leave out or pass many arguments to (INT-037,
//! D-305): the optional (`x?: T`), defaulted (`x = e`) and rest
//! (`...xs: T[]`) parameters of the script's functions, closures and
//! nested functions, as upstream's front end writes them
//! (`docs/runtime-contract.md` §2.6).
//!
//! - A parameter's slot is the type TypeScript declares it with, and
//!   `undefined` too where a call may leave it out (an optional or a
//!   defaulted one, upstream's `widen_optional`): a call passes
//!   `undefined` for an argument it leaves out (`calls`; of a function's
//!   value, none, which it reads as `undefined`: `passed_arguments`). Its
//!   `TypedParam` is `optional` then, and a defaulted one's `default` is
//!   `DefaultValue::Undefined` (upstream's `signatures`), so the default
//!   runs in the callee, at each call, as JavaScript runs it. A rest
//!   parameter is the array a call packs its arguments into.
//! - A function with a defaulted parameter runs its parameters'
//!   initialization before its body (upstream's `param_defaults`): one
//!   `AssignLocal` a parameter, in order, each in
//!   `parameter_initializations`; a defaulted one's value is
//!   `input === undefined ? default : input` (the input cast to the slot
//!   less `undefined`), any other one's its input, and each input is a
//!   read of the argument the call passed (`parameter_inputs`). The body
//!   is then the block of the initializations followed by the body
//!   (`parameter_default_prologues`, their count). A default is lowered
//!   where it runs, after the parameters before it: a read of one is the
//!   checker's, at its type there.
//! - A read of a defaulted parameter has the type TypeScript gives it,
//!   which holds no `undefined` once the default ran (`x: number = 1`
//!   reads as `number`): its slot's value viewed as that type, the
//!   `Narrowed` a narrowed read is (`narrowing`).
//!
//! A rest parameter of a tuple's type holds the tuple of the arguments a
//! call writes (INT-044, D-315): a call packs them as a tuple, and the
//! function's type has that rest parameter of its slot
//! ([`with_tuple_rest`]), as a function type of one does (`structures`'
//! `lower_function_type`, D-316).
//!
//! A rest parameter of a type parameter's type (`...xs: T`, or a generic
//! value's, `calls::is_generic_rest`) keeps its type: a call packs the
//! array or the tuple it instantiates the type parameter with (INT-050).
//!
//! A parameter that is a pattern is a temporary of its own
//! (`#pattern_<n>`), taken apart in the prologue after its initialization,
//! so the prologue runs where a parameter is a pattern too (`patterns`,
//! INT-057, D-373). `this` (O-60's rejection, `receivers`), or a rest
//! parameter of a type that is neither an array, a tuple nor a generic
//! value (`Readonly<T>`, I-250) is refused where it is.

use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::typed_ast::{TypedExprKind, TypedParam, TypedStmtKind};
use submilli_front_end::{BinOp, DefaultValue, ExprId, GenericParameters, Ident, StmtId, Type};

use super::kept_memory::bytes_of;
use super::script::{Lowerer, Step, Stop, present};
use super::structures::without_undefined;
use crate::ast::Ast;
use crate::prelude::{Node, SymbolId, SyntaxKind};

/// A parameter of a function the lowering takes, before its function's
/// body: its node, symbol and types.
#[derive(Clone)]
pub(super) struct Parameter {
    pub(super) node: Node,
    /// Its name: the source's, or, of a pattern, a temporary of its own
    /// (`#pattern_<n>`), which the pattern's statements take apart in the
    /// prologue (`patterns`).
    pub(super) name: Ident,
    /// Its pattern, where its name is one.
    pub(super) pattern: Option<Node>,
    pub(super) symbol: SymbolId,
    /// The type TypeScript declares it with, lowered: the checker's type
    /// of its symbol, which its reads have before any narrowing.
    pub(super) declared: Type,
    /// The type its slot holds: `declared`, with `undefined` for a
    /// parameter a call may leave out.
    pub(super) slot: Type,
    /// The type a defaulted parameter holds once its default ran: the slot
    /// less `undefined`, or the slot where the default may be `undefined`
    /// itself and the declared type holds it (the checker's
    /// `removeOptionalityFromDeclaredType`, TypeScript's initial type of
    /// the parameter's reads); the slot for any other parameter.
    pub(super) initialized: Type,
    pub(super) form: Form,
}

/// What a parameter's syntax makes of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Form {
    Required,
    /// Marked `?`.
    Optional,
    /// With an initializer, the default (`?` and an initializer together
    /// are the pin's error, TS1015: the default runs).
    Defaulted(Node),
    /// Marked `...`.
    Rest,
}

impl Form {
    /// Whether a call may leave the argument out, so that the slot holds
    /// `undefined` too (upstream's `ParamDecl::is_omittable`).
    pub(super) fn is_omittable(self) -> bool {
        matches!(self, Form::Optional | Form::Defaulted(_))
    }
}

/// The form of `parameter`, where it is a parameter the lowering takes: a
/// name or a pattern (INT-057), with no modifier but a constructor's
/// parameter property's (INT-024, `classes`), and no `this`.
pub(super) fn parameter_form(ast: &Ast, parameter: Node) -> Option<Form> {
    let name = parameter.name(ast);
    let named = match name.kind(ast) {
        SyntaxKind::Identifier => name.text(ast) != "this",
        _ => super::patterns::is_pattern(ast, name),
    };
    // A defence: a parameter property is the pin's error outside a
    // constructor (TS2369). A decorator is row `decorators`' (PRF-001).
    let modifiers = parameter.modifiers(ast).nodes(ast);
    let property = name.kind(ast) == SyntaxKind::Identifier
        && parameter.parent(ast).kind(ast) == SyntaxKind::Constructor
        && modifiers
            .iter()
            .all(|modifier| modifier.kind(ast) != SyntaxKind::Decorator);
    let lowerable = named && (modifiers.is_empty() || property);
    if !lowerable {
        return None;
    }
    Some(if parameter.dot_dot_dot_token(ast).is_some() {
        Form::Rest
    } else if let Some(initializer) = present(parameter.initializer(ast)) {
        Form::Defaulted(initializer)
    } else if parameter.question_token(ast).is_some() {
        Form::Optional
    } else {
        Form::Required
    })
}

/// How many of the fixed parameters of the forms `forms` a call may leave
/// out: the omittable ones at the end, before a rest parameter (upstream's
/// `optional_parameter_count`, the function type's `optional`).
pub(super) fn omittable_count(forms: &[Form]) -> usize {
    forms
        .iter()
        .rev()
        .skip_while(|form| **form == Form::Rest)
        .take_while(|form| form.is_omittable())
        .count()
}

/// The type of a function of the slots `slots`, the last a rest parameter
/// of a tuple's type, and `optional` omittable ones before it, whose type
/// the checker reads as `own` (INT-044, D-315, D-316): the function holds
/// the tuple of the arguments a call writes, so its type has the rest
/// parameter of its slots (as its declaration writes the tuple, an
/// alias's label kept), and the result and the predicate of `own`. A value
/// of it held at a type of fixed parameters is converted where it is held,
/// as any function value of another type is.
pub(super) fn with_tuple_rest(own: Type, slots: Vec<Type>, optional: usize) -> Type {
    match own {
        Type::Function {
            generics,
            ret,
            predicate,
            ..
        } => Type::Function {
            generics,
            params: slots,
            optional,
            ret,
            predicate,
            has_rest: true,
        },
        own => own,
    }
}

/// Whether the last of the forms `forms` is a rest parameter.
pub(super) fn has_rest(forms: &[Form]) -> bool {
    forms.last() == Some(&Form::Rest)
}

/// A part of a function's header that stops the function only after the
/// rest of its header and its body are walked for refusals of their own
/// (D-617 (4), I-529, I-534): one an error covers, or one refused as
/// rooted at a refused alias, which the fixed program lowers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PastStop {
    Covered,
    Rooted,
}

impl PastStop {
    /// The function's stop: the error's where one covers a part (its
    /// root, whose search reports the header's syntax), else the alias's.
    pub(super) fn stop(self) -> Stop {
        match self {
            PastStop::Covered => Stop::Covered,
            PastStop::Rooted => Stop::Refused,
        }
    }

    /// `found` with `next` met too: an error's cover where one is.
    pub(super) fn join(found: Option<Self>, next: Self) -> Self {
        match found {
            Some(PastStop::Covered) => PastStop::Covered,
            _ => next,
        }
    }

    /// The stop of two halves of a construct, each of its own or none.
    pub(super) fn either(one: Option<Self>, other: Option<Self>) -> Option<Self> {
        match other {
            Some(other) => Some(PastStop::join(one, other)),
            None => one,
        }
    }
}

/// How [`Lowerer::header_type_parameters`] names a type parameter: as
/// written (a top-level function's, `lower_function`), or as the scope
/// renames it (a closure's or a method's, `type_parameter_name`).
#[derive(Clone, Copy)]
pub(super) enum TypeParameterNaming {
    Written,
    Renamed,
}

/// What a bound's stop does to the type parameters it is of
/// (`lower_type_parameters`): ends them, or, of a covered or rooted bound,
/// is set aside while the rest are asked ([`Lowerer::header_type_parameters`]).
#[derive(Clone, Copy)]
enum BoundStops {
    End,
    WalkPast,
}

/// Where a part's walk started: how many uses were refused as rooted at a
/// refused alias ([`PastStop`]).
#[derive(Clone, Copy)]
pub(super) struct PartMark {
    rooted: usize,
}

/// The parameters of a function's header: those lowered, and those a
/// covered or rooted part of stopped ([`PastStop`]), with the stop.
pub(super) struct HeaderParameters {
    pub(super) lowered: Vec<Parameter>,
    pub(super) stopped: Vec<Node>,
    pub(super) stop: Option<PastStop>,
}

impl Lowerer<'_, '_> {
    /// The refusal of `parameter`, of a form the lowering does not take
    /// ([`parameter_form`]), which the pin's error of a modifier covers.
    fn refuse_parameter_form(&mut self, parameter: Node) -> Stop {
        match self.is_modifier_reported(parameter) {
            Ok(true) => Stop::Covered,
            Ok(false) => self.refuse_syntax_kind(parameter),
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// Whether the pin reports a modifier of `parameter` where it allows
    /// none, at the parameter (TS2369, a parameter property outside a
    /// constructor; TS1187, one of a pattern) or at the modifier (TS1090,
    /// `static`): the parameter lowers once that error is fixed.
    pub(super) fn is_modifier_reported(&self, parameter: Node) -> Result<bool, CompilerFailure> {
        let modifiers = parameter.modifiers(self.ast).nodes(self.ast);
        if modifiers.is_empty() {
            return Ok(false);
        }
        for node in std::iter::once(parameter).chain(modifiers.iter()) {
            if self.is_error_at(node)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The parameter `parameter` of a function the lowering takes, the
    /// function's last where `last` says, with its types, refused where its
    /// form is outside the subset.
    pub(super) fn lower_parameter_header(
        &mut self,
        parameter: Node,
        last: bool,
    ) -> Step<Parameter> {
        let ast = self.ast;
        // (A `this` parameter is O-60's rejection, `receivers`.)
        if crate::ast::is_this_parameter(ast, parameter) {
            return Err(self.refuse_this_parameter(parameter));
        }
        let Some(form) = parameter_form(ast, parameter) else {
            return Err(self.refuse_parameter_form(parameter));
        };
        // A parameter of no `?` that TypeScript reads as optional all the
        // same (`isOptionalParameter`): an unannotated one of a function
        // called where it is written, past the call's arguments.
        let form = if form == Form::Required && self.checker.is_optional_parameter(parameter) {
            Form::Optional
        } else {
            form
        };
        // A rest parameter before another (TS1014) or with an initializer
        // (TS1186, which JavaScript rejects too) is the pin's error, at it:
        // refused under it, so covered.
        if form == Form::Rest && (!last || parameter.initializer(ast).is_some()) {
            return Err(self.refuse_kind(parameter));
        }
        // (A pattern's parameter has a symbol of its own, `__<index>`.)
        let symbol = self.parameter_symbol(parameter);
        let declared_id = self.slot_type(symbol);
        let name_node = parameter.name(ast);
        let pattern = super::patterns::is_pattern(ast, name_node).then_some(name_node);
        let name = match pattern {
            Some(pattern) => {
                let span = self.span(pattern)?;
                self.temporary(super::patterns::PARAMETER_TEMPORARY, span)
            }
            None => self.ident(name_node)?,
        };
        // (A generic function type is written as a parameter's type,
        // INT-038, as anywhere since INT-049.)
        let declared =
            self.lower_annotated_type_at(declared_id, parameter, present(parameter.type_(ast)))?;
        // The callee of a rest parameter sees what a call packs: an array
        // (through an alias too, INT-044), or the tuple of a tuple's type,
        // which holds the written arguments as JavaScript passes them
        // (D-315). One of a type parameter's holds the array or the tuple
        // the call instantiates it with (INT-050).
        if form == Form::Rest && !self.is_rest_slot_of(declared_id, &declared) {
            let text = self.type_text(declared_id);
            let construct = format!("a rest parameter of the type `{text}`");
            return Err(self.refuse(parameter, &construct));
        }
        let slot =
            submilli_front_end::ObjectField::widen_optional(form.is_omittable(), declared.clone());
        let initialized = match form {
            Form::Defaulted(_) => {
                // (The question reads the type the check cached for the
                // default, `checkExpressionCached`: no instantiation, so no
                // `begin_query`.)
                let initial = self
                    .checker
                    .remove_optionality_from_declared_type(declared_id, parameter);
                // (A slot of a type of the lowering's own holds `undefined` where
                // the default may give it.)
                let may_stay = initial == declared_id || self.has_wider_slot(symbol);
                if may_stay && holds_undefined(&declared) {
                    slot.clone()
                } else {
                    without_undefined(slot.clone())
                }
            }
            Form::Required | Form::Optional | Form::Rest => slot.clone(),
        };
        // (`slot`, `initialized` and the local's own copy.)
        self.charge_bytes(bytes_of(&slot).saturating_mul(3));
        Ok(Parameter {
            node: parameter,
            name,
            pattern,
            symbol,
            declared,
            slot,
            initialized,
            form,
        })
    }

    /// Where a part's walk starts ([`Self::past_stop`]).
    pub(super) fn part_mark(&self) -> PartMark {
        PartMark {
            rooted: self.rooted_search.rooted(),
        }
    }

    /// The stop of a construct's parts so far, `found`, with `stop`, of a
    /// part whose walk started at `mark`: an error's cover or a refusal
    /// rooted at a refused alias, no error of its own after it, is a stop
    /// the rest of the construct is walked past ([`PastStop`]); any other
    /// stop ends the construct, as it does in the fixed program.
    pub(super) fn past_stop(
        &self,
        found: Option<PastStop>,
        stop: Stop,
        mark: PartMark,
    ) -> Result<PastStop, Stop> {
        match stop {
            Stop::Covered => Ok(PastStop::join(found, PastStop::Covered)),
            Stop::Refused if self.is_rooted_since(mark) => {
                Ok(PastStop::join(found, PastStop::Rooted))
            }
            stop => Err(stop),
        }
    }

    /// Whether a refusal of a part whose walk started at `mark` is rooted
    /// at a refused alias, a stop the rest of a construct is walked past
    /// ([`Self::past_stop`]).
    pub(super) fn is_rooted_since(&self, mark: PartMark) -> bool {
        self.rooted_search
            .is_rooted_stop(mark.rooted, self.refusal_mark())
    }

    /// The type parameters the function `declaration` writes, each named
    /// as `naming` says, with their bounds: a bound an error covers, or
    /// one rooted at a refused alias, is left out with its stop, the rest
    /// asked past it (I-540): the fixed program lowers it, so the rest of
    /// the header and the body are walked past it as past a parameter so
    /// stopped (D-630 (1)). Any other stop ends the function.
    pub(super) fn header_type_parameters(
        &mut self,
        declaration: Node,
        naming: TypeParameterNaming,
    ) -> Step<(GenericParameters, Option<PastStop>)> {
        self.lower_type_parameters(declaration, naming, BoundStops::WalkPast)
    }

    /// The type parameters the class, the interface or the alias
    /// `declaration` writes, named as the scope renames them, with their
    /// bounds and defaults, past a covered or rooted one's stop, as
    /// [`Self::header_type_parameters`] asks a function's: the fixed program
    /// lowers it, and so builds the declaration (I-551).
    pub(super) fn declared_type_parameters(
        &mut self,
        declaration: Node,
    ) -> Step<(GenericParameters, Option<PastStop>)> {
        self.header_type_parameters(declaration, TypeParameterNaming::Renamed)
    }

    /// The type parameters `declaration` writes, named as the scope renames
    /// them, with their bounds and defaults; any stop of one ends them.
    pub(super) fn type_parameters_of(&mut self, declaration: Node) -> Step<GenericParameters> {
        self.lower_type_parameters(declaration, TypeParameterNaming::Renamed, BoundStops::End)
            .map(|(generics, _)| generics)
    }

    /// The type parameters `declaration` writes, each named as `naming`
    /// says, with their bounds and defaults, a stop of one handled as
    /// `stops` says.
    fn lower_type_parameters(
        &mut self,
        declaration: Node,
        naming: TypeParameterNaming,
        stops: BoundStops,
    ) -> Step<(GenericParameters, Option<PastStop>)> {
        let ast = self.ast;
        let mut generics = GenericParameters::default();
        let mut past = None;
        for parameter in declaration.type_parameters(ast).iter() {
            let name = match naming {
                TypeParameterNaming::Written => {
                    crate::sources::literal_text(parameter.name(ast).text(ast))
                }
                TypeParameterNaming::Renamed => self.type_parameter_name(parameter),
            };
            // Its bound, then its default (CD-036: `<T = string>`, which a
            // consumer of a package's declaration fills an omitted type
            // argument with), each lowered as written.
            let written = [
                (present(parameter.constraint(ast)), false),
                (present(parameter.default_type(ast)), true),
            ];
            for (node, is_default) in written {
                let Some(node) = node else {
                    continue;
                };
                let type_id = self.checker.get_type_from_type_node(node);
                let mark = self.part_mark();
                match self.lower_annotated_type_at(type_id, parameter, Some(node)) {
                    Ok(lowered) => {
                        let into = if is_default {
                            &mut generics.defaults
                        } else {
                            &mut generics.constraints
                        };
                        into.insert(name.clone(), lowered);
                    }
                    Err(stop) => match stops {
                        BoundStops::End => return Err(stop),
                        BoundStops::WalkPast => past = Some(self.past_stop(past, stop, mark)?),
                    },
                }
            }
            generics.names.push(name);
        }
        Ok((generics, past))
    }

    /// The parameters of the function `declaration`'s header: each lowered,
    /// or, where a covered or rooted part stops it, set aside with the
    /// stop, the rest asked all the same (D-617 (4)), past `past`, the stop
    /// of the parts asked before them (its type parameters' bounds,
    /// [`Self::header_type_parameters`]). A `this` parameter an error
    /// covers stops the header at once, as at the base: its reads, which
    /// the covering walk does not link to it, may make the result.
    pub(super) fn lower_header_parameters(
        &mut self,
        declaration: Node,
        past: Option<PastStop>,
    ) -> Step<HeaderParameters> {
        let ast = self.ast;
        let parameters = declaration.parameters(ast);
        let count = parameters.len();
        let mut header = HeaderParameters {
            lowered: Vec::with_capacity(count),
            stopped: Vec::new(),
            stop: past,
        };
        for (index, parameter) in parameters.iter().enumerate() {
            let last = index.saturating_add(1) == count;
            let mark = self.part_mark();
            match self.lower_parameter_header(parameter, last) {
                Ok(lowered) => header.lowered.push(lowered),
                Err(Stop::Covered) if crate::ast::is_this_parameter(ast, parameter) => {
                    return Err(Stop::Covered);
                }
                Err(stop) => {
                    header.stop = Some(self.past_stop(header.stop, stop, mark)?);
                    header.stopped.push(parameter);
                }
            }
        }
        Ok(header)
    }

    /// The parameters `stopped` a covered or rooted part of stopped
    /// ([`Self::lower_header_parameters`]), before their function's body is
    /// walked: their names are refused (a read of one is their stop's, a use
    /// the fixed program lowers, which its statement is searched past), and
    /// each default is searched for refusals of its own as under a
    /// placeholder, where the fixed program lowers it (in the prologue,
    /// after the parameters before it, which are bound).
    pub(super) fn set_aside_parameters(&mut self, stopped: &[Node]) -> Step<()> {
        for parameter in stopped {
            self.refuse_stopped_declarations(*parameter);
        }
        for parameter in stopped {
            self.report_in_covered_binding(*parameter)?;
        }
        Ok(())
    }

    /// Searches the default of the parameter `parameter`, which the fixed
    /// program lowers, and then, where that is refused for nothing of its own,
    /// the pattern it names.
    pub(super) fn report_in_covered_binding(&mut self, parameter: Node) -> Step<()> {
        let mark = self.refusal_mark();
        if let Some(initializer) = present(parameter.initializer(self.ast)) {
            self.report_unlowered_under(initializer)?;
        }
        let name = parameter.name(self.ast);
        if !super::patterns::is_pattern(self.ast, name) {
            return Ok(());
        }
        if self.refusal_mark() == mark {
            self.report_in_pattern_of(parameter)
        } else {
            self.report_unlowered_in_pattern(name)
        }
    }

    /// The symbol the body's references to `parameter` resolve to: its
    /// declaration's, but for a constructor's parameter property, whose
    /// declaration's symbol is the property (TypeScript's binder declares
    /// it twice), the parameter of the constructor's locals (the checker's
    /// `getSymbolsOfParameterPropertyDeclaration`, INT-024).
    fn parameter_symbol(&mut self, parameter: Node) -> SymbolId {
        let ast = self.ast;
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        let name = parameter.name(ast);
        let constructor = parameter.parent(ast);
        if constructor.kind(ast) != SyntaxKind::Constructor
            || name.kind(ast) != SyntaxKind::Identifier
            || !parameter
                .modifier_flags(ast)
                .intersects(crate::prelude::ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
        {
            return symbol;
        }
        // (The identifier's own text, interned by the parser: looked up.)
        let Some(key) = ast.names.find(name.text(ast)) else {
            return symbol;
        };
        let local = self.checker.get_symbol(
            constructor.locals(ast),
            &key,
            crate::prelude::SymbolFlags::VALUE,
        );
        if local.is_some() { local } else { symbol }
    }

    /// Binds `params` as locals of the current scope, each at its slot's
    /// type, and gives their `TypedParam`s: a defaulted one's reads are
    /// viewed as the checker's type (`narrowing`).
    pub(super) fn bind_parameters(&mut self, params: &[Parameter]) -> Step<Vec<TypedParam>> {
        let ast = self.ast;
        let mut typed = Vec::with_capacity(params.len());
        for param in params {
            let name = param.name.clone();
            // As written, before the slot's `undefined` (upstream's
            // `authored_parameter_types`).
            self.keep_authored_parameter_type(name.span, param.declared.clone());
            // A structural slot's shape is the back end's representation of
            // its values.
            self.collect_shapes(&param.slot);
            self.bind_local(param.symbol, param.slot.clone());
            // (A rest parameter of an interface over an array is held as the
            // array, `rest_base`.)
            let is_based = param.form == Form::Rest && {
                let declared = self.checker.get_type_of_symbol(param.symbol);
                self.rest_base(declared) != declared
            };
            if matches!(param.form, Form::Defaulted(_)) || is_based {
                self.widened_slots.insert(param.symbol);
            }
            if is_based {
                self.based_rests.insert(param.symbol);
            }
            typed.push(typed_param(name, param));
        }
        Ok(typed)
    }

    /// The initializations of `params` (bound) that run before the body
    /// `body` of their function: none where no parameter is defaulted or
    /// a pattern; else one a parameter, in order, each followed by the
    /// statements of its pattern where it has one, which bind its names
    /// (`let`s, as a parameter is one, upstream's `parameter_bindings`),
    /// each a level below `body`'s wrapping block, at whose level the walk
    /// is.
    pub(super) fn lower_parameter_prologue(&mut self, params: &[Parameter]) -> Step<Vec<StmtId>> {
        if !params
            .iter()
            .any(|param| matches!(param.form, Form::Defaulted(_)) || param.pattern.is_some())
        {
            return Ok(Vec::new());
        }
        // A closure of a default may read a later pattern's name.
        self.note_pending_parameter_patterns(params);
        let mut prologue = Vec::with_capacity(params.len());
        for param in params {
            // The assignment is a level below the block.
            let statement =
                self.below(param.node, 1, |lowerer| lowerer.initialize_parameter(param))?;
            self.keep_parameter_initialization(statement);
            prologue.push(statement);
            // A pattern refused (reported) or covered binds nothing: its
            // names are refused with it, so that the function stays one
            // of the tree and its calls name it, as a refused default's
            // placeholder keeps it; what its walk kept is taken back.
            if let Some(pattern) = param.pattern {
                let mark = self.kept_mark();
                let mut statements = Vec::new();
                let destructured = self.below(param.node, 1, |lowerer| {
                    lowerer.destructure_parameter(param, pattern, &mut statements)
                });
                match destructured {
                    Ok(()) => {
                        // (An iterator's step, `pattern_steps`, initializes
                        // nothing.)
                        for statement in &statements {
                            if self.declares_local(*statement)? {
                                self.keep_parameter_initialization(*statement);
                            }
                        }
                        prologue.extend(statements);
                    }
                    Err(Stop::Refused | Stop::Covered) => {
                        self.discard_since(mark);
                        self.refuse_declarations(param.node);
                        // A name a closure of an earlier default read
                        // ahead is still a local of the tree, holding a
                        // placeholder (`closures`).
                        let names = super::patterns::pattern_names(self.ast, pattern);
                        let declared = self.below(param.node, 1, |lowerer| {
                            lowerer.declare_names_read_ahead(
                                names,
                                submilli_front_end::typed_ast::GlobalKind::Let,
                            )
                        })?;
                        for statement in &declared {
                            self.keep_parameter_initialization(*statement);
                        }
                        prologue.extend(declared);
                    }
                    Err(failure) => return Err(failure),
                }
            }
        }
        Ok(prologue)
    }

    /// Whether `statement` declares a local (a `let` or a `const`).
    fn declares_local(&self, statement: StmtId) -> Step<bool> {
        let kind = &self
            .typed_ast
            .try_stmt(statement)
            .map_err(|error| {
                Stop::Failed(error.into_compiler_failure(
                    submilli_front_end::compiler_error::CompilerStage::Infer,
                ))
            })?
            .kind;
        Ok(matches!(
            kind,
            TypedStmtKind::Let { .. } | TypedStmtKind::Const { .. }
        ))
    }

    /// The statements of the pattern `pattern` of `param`, initialized, in
    /// `statements`, at the current level: its value is the parameter's,
    /// at the type it holds once its default ran.
    fn destructure_parameter(
        &mut self,
        param: &Parameter,
        pattern: Node,
        statements: &mut Vec<StmtId>,
    ) -> Step<()> {
        self.checker.begin_query();
        let checked = self
            .checker
            .get_type_for_binding_element_parent(param.node, crate::prelude::CheckMode::NORMAL);
        if checked.is_nil() {
            return Err(self.refuse_kind(param.node));
        }
        // A defaulted parameter's value is its default's where the argument
        // is `undefined`: where the default cannot be `undefined`, the
        // pattern takes apart its declared type less `undefined`
        // (TypeScript's `getBindingElementTypeFromParentType`, which
        // filters the parent so for its elements), read at its slot less
        // `undefined`.
        let mut checked = checked;
        let mut ty = param.initialized.clone();
        if let Form::Defaulted(initializer) = param.form {
            let initial = self.checker.get_type_of_initializer(initializer);
            if !self
                .checker
                .has_type_facts(initial, crate::prelude::TypeFacts::EQ_UNDEFINED)
            {
                checked = self
                    .checker
                    .get_type_with_facts(checked, crate::prelude::TypeFacts::NE_UNDEFINED);
                ty = without_undefined(param.slot.clone());
            }
        }
        // A narrowed `this` as the default is read as the instance it is
        // narrowed to, as a declaration's pattern reads it (`patterns`).
        // (Only of a parameter of no annotation, whose type is its
        // default's: an annotated one takes other values, review round 3.)
        if let Form::Defaulted(initializer) = param.form
            && present(param.node.type_(self.ast)).is_none()
            && let Some(part) = self.narrowed_this_part(initializer)
        {
            checked = part;
            ty = self.lower_type_at(part, initializer)?;
        }
        let held = super::patterns::Held {
            name: param.name.clone(),
            slot: param.slot.clone(),
            ty,
            checked,
            global: None,
            scope: self.current_scope(),
        };
        if let Form::Defaulted(initializer) = param.form
            && present(param.node.type_(self.ast)).is_none()
        {
            self.note_unreached_held(initializer, &held);
        }
        let mut into = super::patterns::Declared::Locals {
            kind: submilli_front_end::typed_ast::GlobalKind::Let,
            statements,
        };
        self.destructure(pattern, &held, &mut into)
    }

    /// The `AssignLocal` that initializes `param`, at the current level,
    /// its value a level below: from its default where the argument is
    /// `undefined`, else from the argument.
    fn initialize_parameter(&mut self, param: &Parameter) -> Step<StmtId> {
        let ident = param.name.clone();
        let span = ident.span;
        let value = self.below(param.node, 1, |lowerer| match param.form {
            Form::Defaulted(initializer) => lowerer.default_value(param, &ident, initializer),
            Form::Required | Form::Optional | Form::Rest => {
                lowerer.parameter_input(&ident, &param.slot)
            }
        })?;
        self.push_stmt(
            TypedStmtKind::AssignLocal {
                ident,
                target_ty: param.slot.clone(),
                value,
                boxed: false,
                narrowed_shadow_ty: None,
            },
            span,
        )
    }

    /// `input === undefined ? default : input`, the input cast to the
    /// slot less `undefined` (upstream's `lower_parameter_default`), of the
    /// type the parameter holds once its default ran (`initialized`), at
    /// the current level, its parts below: the default is the checker's
    /// expression, which TypeScript holds to the parameter's type
    /// (TS2322).
    fn default_value(
        &mut self,
        param: &Parameter,
        ident: &Ident,
        initializer: Node,
    ) -> Step<ExprId> {
        let span = ident.span;
        let present_ty = without_undefined(param.slot.clone());
        let cond = self.choice_part(
            param,
            ident,
            |lowerer| lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined),
            |input, undefined| {
                let kind = TypedExprKind::Binary {
                    op: BinOp::Eq,
                    lhs: input,
                    rhs: undefined,
                };
                (kind, Type::Boolean)
            },
        )?;
        // A default the checker rejected for the parameter's type (TS2322,
        // at the name) is a placeholder (INT-026).
        // One of a signature of no body (an abstract method's), which the
        // checker reports at the parameter (TS2371) and does not check, is
        // not walked: it has no facts.
        let has_no_body = param.node.parent(self.ast).body(self.ast).is_nil();
        let (then_, _) = if has_no_body && self.is_reported_at(param.node)? {
            self.expression_placeholder(initializer)?
        } else if self.is_rejected_value(param.node, initializer)? {
            self.rejected_placeholder(initializer)?
        } else {
            self.lower_default(initializer)?
        };
        // A slot of `undefined` alone holds no other value (upstream's
        // form for a target of `never`).
        let else_ = if present_ty == Type::Undefined {
            self.below(param.node, 1, |lowerer| {
                lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
            })?
        } else {
            self.choice_part(
                param,
                ident,
                |_| Ok(()),
                |input, ()| {
                    let kind = TypedExprKind::Cast {
                        value: input,
                        target_ty: present_ty.clone(),
                        check: None,
                    };
                    (kind, present_ty.clone())
                },
            )?
        };
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            param.initialized.clone(),
        )
    }

    /// The default `initializer`: its expression, or, where the lowering
    /// refuses a construct in it (reported), the placeholder that takes its
    /// place, as a statement's does, so that the function stays one of the
    /// tree and its calls name it; what the walk kept is taken back.
    fn lower_default(&mut self, initializer: Node) -> Step<(ExprId, Type)> {
        let mark = self.kept_mark();
        let uses = self.rooted_search.uses_mark();
        let lowered = self.lower_expression(initializer);
        // (Searched past a use rooted at a refused alias it stops at, as a
        // statement is, I-534.)
        match self.search_past_rooted(lowered, uses, initializer) {
            Err(Stop::Refused) => {
                self.discard_since(mark);
                self.expression_placeholder(initializer)
            }
            lowered => lowered,
        }
    }

    /// A part of the choice that initializes `param` (the test, the
    /// argument where it is present), a level below the choice, which
    /// `part` builds from the read of the argument a level below the part
    /// and what `beside` pushes there.
    fn choice_part<B>(
        &mut self,
        param: &Parameter,
        ident: &Ident,
        beside: impl FnOnce(&mut Self) -> Step<B>,
        part: impl FnOnce(ExprId, B) -> (TypedExprKind, Type),
    ) -> Step<ExprId> {
        self.below(param.node, 1, |lowerer| {
            let (input, besides) = lowerer.below(param.node, 1, |lowerer| {
                let input = lowerer.parameter_input(ident, &param.slot)?;
                Ok((input, beside(lowerer)?))
            })?;
            let (kind, ty) = part(input, besides);
            lowerer.push_expr(kind, ident.span, ty)
        })
    }

    /// A read of the argument a call passed for the parameter `ident`,
    /// before the parameter is initialized (`parameter_inputs`).
    fn parameter_input(&mut self, ident: &Ident, slot: &Type) -> Step<ExprId> {
        let input = self.push_expr(
            TypedExprKind::LocalRef {
                ident: ident.clone(),
                boxed: false,
            },
            ident.span,
            slot.clone(),
        )?;
        self.keep_parameter_input(input);
        Ok(input)
    }

    /// The body `body` after the initializations `prologue` of its
    /// function's parameters: itself where there are none, else the block
    /// of both, whose first statements `parameter_default_prologues`
    /// counts.
    pub(super) fn wrap_in_prologue(
        &mut self,
        prologue: Vec<StmtId>,
        body: StmtId,
        at: Node,
    ) -> Step<StmtId> {
        if prologue.is_empty() {
            return Ok(body);
        }
        let count = prologue.len();
        let mut statements = prologue;
        statements.push(body);
        let span = self.span(at)?;
        let wrapped = self.push_stmt(TypedStmtKind::Block(statements), span)?;
        self.keep_parameter_prologue(wrapped, count);
        Ok(wrapped)
    }
}

/// Whether `ty` is a union that holds `undefined` (named by an alias too),
/// so that the slot less `undefined` is another type: the member that
/// `structures::without_undefined` removes, which no alias labels (the
/// checker's `undefined` has none). (`undefined` alone and `unknown` are
/// their own slot less `undefined`: `without_undefined` leaves them.)
fn holds_undefined(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Union(members) if members.contains(&Type::Undefined))
}

/// The `TypedParam` of `param`, named `name`.
pub(super) fn typed_param(name: Ident, param: &Parameter) -> TypedParam {
    TypedParam {
        name,
        optional: param.form.is_omittable(),
        ty: param.slot.clone(),
        boxed: false,
        rest: param.form == Form::Rest,
        default: matches!(param.form, Form::Defaulted(_)).then_some(DefaultValue::Undefined),
    }
}
