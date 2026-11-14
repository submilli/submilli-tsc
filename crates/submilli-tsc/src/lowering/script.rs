//! The lowering of a script (D-154): the walk's state ([`Lowerer`]), the
//! script's top level (its imports, functions and globals), and what every
//! node of the walk shares: spans, names, the bindings a reference can
//! name, the bound on the typed tree's height, and how a construct outside
//! the subset stops the walk (an STC0025 error, D-157).

use std::collections::BTreeSet;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::mangle;
use submilli_front_end::narrowing::ScopeId;
use submilli_front_end::typed_ast::{
    GlobalKind, TypedExpr, TypedExprKind, TypedFunction, TypedGlobal, TypedParam, TypedStmt,
    TypedStmtKind,
};
use submilli_front_end::{
    Diagnostic, ExprId, GenericParameters, Ident, MangledName, Shape, Span, StmtId, Type, TypedAst,
};

use super::declarations::ScriptTypes;
use super::declared::Library;
use super::validate::Externals;

use crate::ast::Ast;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    Checker, Node, NodeFlags, SymbolId, SyntaxKind, TypeId, TypePredicateId, is_declaration,
};
use crate::scanner_util::{get_token_pos_of_node, is_white_space_like};
use crate::sources::{Files, text_of};

/// The most levels a typed tree has: the bound of the lowering's own
/// recursion over the syntax tree and of the validator's over the typed
/// one. It is the contract's measure and number (`tree_height`,
/// `MAX_TYPED_HEIGHT`, which the back end's `capture`, `desugar` and
/// `codegen` hold a tree to as they walk it recursively), so a tree the
/// lowering returns is one the contract admits.
pub(super) const MAX_TYPED_HEIGHT: u32 = 1024;

/// Why a function's own type is outside the subset though its signature's
/// types are in it.
#[derive(Clone, Copy)]
pub(super) enum OwnType {
    /// It is no function type the subset has (an expando, a parameter that
    /// is not required, a predicate).
    Outside(TypeId),
}

/// Why the walk of a construct stopped.
pub(super) enum Stop {
    /// It is outside the subset; its STC0025 error is recorded. The walk
    /// goes on with the next statement, so every such construct is
    /// reported.
    Refused,
    /// An internal failure or a limit: the whole lowering stops.
    Failed(CompilerFailure),
}

impl From<CompilerFailure> for Stop {
    fn from(failure: CompilerFailure) -> Self {
        Stop::Failed(failure)
    }
}

pub(super) type Step<T> = Result<T, Stop>;

/// What a reference names.
#[derive(Clone, Debug)]
pub(super) enum Binding {
    /// A parameter or a function-local `let` or `const`, with its declared
    /// type and the scope that declares it.
    Local(Type, ScopeId),
    /// A top-level `let` or `const`, with its mangled name and declared
    /// type.
    Global(MangledName, Type),
    /// A top-level function, with its mangled name.
    Function(MangledName),
}

/// The signature of a generic function of the script as its calls read
/// it: how many type parameters it has, and its parameters' and result's
/// declared types, which name them (`Type::TypeVar`).
pub(super) struct GenericSignature {
    pub(super) type_parameters: usize,
    pub(super) params: Vec<Type>,
    pub(super) ret: Type,
}

/// The state of the walk of one script.
pub(super) struct Lowerer<'l, 'a> {
    pub(super) ast: &'a Ast,
    pub(super) checker: &'l mut Checker<'a>,
    files: &'l Files<'l>,
    /// The global scope's rendered files (`declared`).
    pub(super) library: Library<'l>,
    /// The script's file.
    pub(super) root: Node,
    package: &'l str,
    pub(super) typed_ast: TypedAst,
    refusals: Vec<Diagnostic>,
    /// The bindings by symbol: the script's functions and globals from the
    /// start, each local from its declaration on.
    bindings: FxHashMap<SymbolId, Binding>,
    /// The symbols a refused statement declares: a read of one is no new
    /// error, the declaration's is the root (no cascade).
    refused: FxHashSet<SymbolId>,
    /// The functions whose signature is in the subset but whose own type is
    /// not (an expando, a `void` parameter), by symbol: their declaration
    /// is refused at the name.
    refused_function_types: FxHashMap<SymbolId, OwnType>,
    /// The script's generic functions, by symbol.
    generic_functions: FxHashMap<SymbolId, Rc<GenericSignature>>,
    /// What the tree names outside itself, for the validator.
    pub(super) externals: Externals,
    /// The structural types whose shapes are in `typed_ast.shapes`.
    shaped: BTreeSet<Type>,
    /// The runtime tests of the interfaces of the global scope asked for
    /// (`interfaces`).
    pub(super) interfaces: super::interfaces::InterfaceTests<'l>,
    /// The height of the typed tree at the node being lowered.
    depth: u32,
    /// Whether the walk is in a function's body (not at the top level).
    pub(super) in_function: bool,
    /// Each checker type lowered so far (`None`: outside the subset).
    pub(super) lowered_types: FxHashMap<TypeId, Result<Type, super::types::Outside>>,
    /// The aliases that each kept lowering writes out with their bodies
    /// (`Type::Alias`), for the kept types that write any (`types`).
    pub(super) lowered_labels: FxHashMap<TypeId, Vec<SymbolId>>,
    /// The types of the tree's expressions, each with the span of its
    /// first expression: what the runtime tests are built for
    /// (`runtime_tests`).
    pub(super) tested_types: std::collections::BTreeMap<Type, Span>,
    /// The references whose test was recorded inside a test of their own
    /// interface or class, so that what they hold was not followed
    /// (`runtime_tests`).
    pub(super) unfollowed_tests: std::collections::BTreeSet<Type>,
    /// The checker's text of each type a refusal named, and how many
    /// times the checker printed one.
    type_texts: FxHashMap<TypeId, Rc<str>>,
    /// The names a refusal quotes of the type each placeholder asked
    /// about stands for, shortened: the type's own and its package's
    /// (`None`: the placeholder stands for no type of a package).
    unsupplied_names: FxHashMap<SymbolId, Option<Rc<(String, String)>>>,
    printed_types: usize,
    /// The first token's start of each node start asked for.
    token_starts: PositionMemo,
    /// How many constructs were refused without an error of their own, as
    /// ones whose root is the error of a declaration of the script (less
    /// those of a declaration built again that then stood,
    /// `declare_types`).
    rooted_elsewhere: usize,
    /// The aliases synthesized for utility types applied inside their own
    /// argument's definition (`declarations`), and each one's by the
    /// checker's type of the application.
    pub(super) synthesized: Vec<super::declarations::Synthesized>,
    pub(super) synthesized_by_type: FxHashMap<TypeId, usize>,
    /// The names a declaration that renames the type parameters it lifts
    /// writes them by, while it is built (`declarations`).
    pub(super) renamed_type_parameters: FxHashMap<TypeId, String>,
    /// The names of the type variables that mapped types and `infer` bind
    /// (`operators`), by the checker's type parameter, and the names of the
    /// script's own type parameters they avoid, found once.
    pub(super) binder_names: FxHashMap<TypeId, String>,
    pub(super) script_type_parameters: std::cell::OnceCell<super::operators::ScriptNames>,
    /// The names the lowering gave type variables (`operators`), and the
    /// next suffix to try for each own name.
    pub(super) generated_names: FxHashSet<String>,
    pub(super) next_name_suffix: FxHashMap<String, u32>,
    /// The names of an inherited method's type parameters while its
    /// signature is lowered (`declarations`), which a type variable bound
    /// inside it avoids: a base of the global scope declares them, so
    /// the script's names do not hold them.
    pub(super) inherited_names: FxHashSet<String>,
    /// For each alias of the internal file met, whether its declaration
    /// names it inside its own body (`named`).
    pub(super) aliases_naming_themselves: FxHashMap<SymbolId, bool>,
    /// The narrowed reads' state (`narrowing`).
    pub(super) narrowing: super::narrowing::Narrowing,
    /// The top-level function whose body is being lowered.
    pub(super) current_function: Option<Node>,
    /// The declaration of the script whose entry is being built.
    pub(super) building: Option<SymbolId>,
    /// The aliases of the script that failures met while the current
    /// declaration is built were left to (`leave_to_alias`). A
    /// lowering that failed after one was left is not kept: whose failure
    /// it is depends on what is being built.
    pub(super) left_to_aliases: Vec<SymbolId>,
    /// Why each type whose failure was not kept for that reason is
    /// outside the subset, while the current declaration is built.
    pub(super) unkept_outside: FxHashMap<TypeId, super::types::Outside>,
    /// Whether such a failure is left to the alias; off while a
    /// declaration is built again to report its own (`declare_types`).
    pub(super) leave_to_aliases: bool,
    /// For the tests that lower the types of the global scope's own
    /// declarations: a type parameter of any declaration lowers by its
    /// name.
    #[cfg(test)]
    pub(super) any_type_parameter: bool,
}

/// A memo of source positions by position: one owner, never borrowed
/// across a call, so the borrow cannot fail (a failed one recomputes).
#[derive(Default)]
struct PositionMemo(std::cell::RefCell<FxHashMap<i32, i32>>);

impl PositionMemo {
    fn get(&self, key: i32) -> Option<i32> {
        self.0.try_borrow().ok()?.get(&key).copied()
    }

    fn insert(&self, key: i32, position: i32) {
        if let Ok(mut memo) = self.0.try_borrow_mut() {
            memo.insert(key, position);
        }
    }
}

/// The typed AST of the script `root`, or the STC0025 errors of what it
/// cannot express.
///
/// # Errors
///
/// An internal failure, or a limit: a tree taller than
/// [`MAX_TYPED_HEIGHT`] or a type past the contract's type limits, each a
/// bound of this compiler's own work.
pub(super) fn lower_script<'a>(
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    library: Library<'_>,
    root: Node,
    package: &str,
) -> Result<Result<(TypedAst, Externals), Vec<Diagnostic>>, CompilerFailure> {
    lower_script_counting(ast, checker, files, library, root, package).map(|(lowered, _)| lowered)
}

/// What a lowering did that its bounds are stated in.
#[derive(Clone, Debug, Default)]
pub(super) struct Work {
    /// How many times it asked the checker's text of a type, for its
    /// refusals.
    pub(super) printed_types: usize,
    /// How many times it looked a declaration's entry up by its path.
    pub(super) entry_lookups: usize,
    /// How many declarations its walks of the lists of more than one
    /// declaration read.
    pub(super) listed_declarations: usize,
    /// How many runtime tests of interfaces it built.
    pub(super) interface_tests_built: usize,
    /// How many questions it asked the checker's relation.
    pub(super) relations_asked: usize,
    /// The entries of the script's own types it built.
    #[cfg(test)]
    pub(super) entries: Vec<submilli_front_end::TypeSymbol>,
}

/// [`lower_script`], with the work it did.
pub(super) fn lower_script_counting<'a>(
    ast: &'a Ast,
    checker: &mut Checker<'a>,
    files: &Files<'_>,
    library: Library<'_>,
    root: Node,
    package: &str,
) -> Result<(Result<(TypedAst, Externals), Vec<Diagnostic>>, Work), CompilerFailure> {
    // The types the script declares, found before anything is lowered so
    // that any type can name any of them (INT-016).
    let script_types = ScriptTypes::find(ast, checker, files, root, package)?;
    let library = library.with_script(&script_types);
    let mut lowerer = Lowerer::new(ast, checker, files, library, root, package);
    lowerer.declare_types()?;
    lowerer.declare_functions()?;
    // The top-level statements but the functions first, in order, so that
    // a function's body, lowered after them, can read every global
    // wherever it is declared (the script's scope is one).
    let statements = root.statements(ast);
    let (functions, others): (Vec<Node>, Vec<Node>) = statements
        .iter()
        .partition(|statement| statement.kind(ast) == SyntaxKind::FunctionDeclaration);
    for statement in others {
        lowerer.go_on(|lowerer| {
            let lowered = lowerer.lower_top_level(statement);
            if matches!(lowered, Err(Stop::Refused)) {
                lowerer.refuse_declarations(statement);
            }
            lowered
        })?;
    }
    for function in functions {
        lowerer.go_on(|lowerer| {
            let lowered = lowerer.lower_function(function)?;
            lowerer.typed_ast.functions.push(lowered);
            Ok(())
        })?;
    }
    // The runtime tests of the tree's types, built now that every type of
    // the script is lowered, then the aliases synthesized for the
    // applications met inside themselves. A script with errors publishes
    // no tree.
    if lowerer.refusals.is_empty() {
        lowerer.go_on(Lowerer::build_runtime_tests)?;
        // After the tests, whose interfaces' members may meet an
        // application inside itself too.
        lowerer.go_on(Lowerer::declare_synthesized_aliases)?;
    }
    let work = Work {
        printed_types: lowerer.printed_types,
        entry_lookups: lowerer.library.entry_lookups(),
        listed_declarations: lowerer.library.listed_declarations(),
        interface_tests_built: lowerer.interfaces.built(),
        relations_asked: lowerer.interfaces.related(),
        #[cfg(test)]
        entries: script_types.built_entries(),
    };
    if lowerer.refusals.is_empty() {
        // A defence: a construct refused for a declaration of the script
        // has that declaration's error.
        if lowerer.rooted_elsewhere > 0 {
            return Err(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: a construct was refused for a declaration that has no error"
                    .to_string(),
            });
        }
        Ok((Ok((lowerer.typed_ast, lowerer.externals)), work))
    } else {
        let mut refusals = lowerer.refusals;
        refusals.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
        Ok((Err(refusals), work))
    }
}

impl<'l, 'a> Lowerer<'l, 'a> {
    /// The walk of the script `root` of `package`, at its start.
    pub(super) fn new(
        ast: &'a Ast,
        checker: &'l mut Checker<'a>,
        files: &'l Files<'l>,
        library: Library<'l>,
        root: Node,
        package: &'l str,
    ) -> Self {
        Lowerer {
            ast,
            checker,
            files,
            library,
            root,
            package,
            typed_ast: TypedAst::with_package(package),
            refusals: Vec::new(),
            bindings: FxHashMap::default(),
            refused: FxHashSet::default(),
            refused_function_types: FxHashMap::default(),
            generic_functions: FxHashMap::default(),
            externals: Externals::default(),
            shaped: BTreeSet::new(),
            interfaces: super::interfaces::InterfaceTests::default(),
            depth: 0,
            in_function: false,
            lowered_types: FxHashMap::default(),
            lowered_labels: FxHashMap::default(),
            tested_types: std::collections::BTreeMap::new(),
            unfollowed_tests: std::collections::BTreeSet::new(),
            type_texts: FxHashMap::default(),
            unsupplied_names: FxHashMap::default(),
            printed_types: 0,
            token_starts: PositionMemo::default(),
            rooted_elsewhere: 0,
            synthesized: Vec::new(),
            synthesized_by_type: FxHashMap::default(),
            renamed_type_parameters: FxHashMap::default(),
            binder_names: FxHashMap::default(),
            script_type_parameters: std::cell::OnceCell::new(),
            generated_names: FxHashSet::default(),
            next_name_suffix: FxHashMap::default(),
            inherited_names: FxHashSet::default(),
            aliases_naming_themselves: FxHashMap::default(),
            narrowing: super::narrowing::Narrowing::default(),
            current_function: None,
            building: None,
            left_to_aliases: Vec::new(),
            unkept_outside: FxHashMap::default(),
            leave_to_aliases: true,
            #[cfg(test)]
            any_type_parameter: false,
        }
    }
}

impl Lowerer<'_, '_> {
    /// Every top-level function is in scope everywhere in the script,
    /// whatever its place. A function whose signature the subset cannot
    /// express still binds its name, so a read or call of it is no new
    /// error (its declaration's is the root); its STC0025 error comes when
    /// it is lowered.
    fn declare_functions(&mut self) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        for statement in self.root.statements(ast).iter() {
            if statement.kind(ast) != SyntaxKind::FunctionDeclaration {
                continue;
            }
            let name = statement.name(ast);
            if name.is_nil() {
                continue;
            }
            let symbol = self.checker.get_symbol_of_declaration(statement);
            let mangled = mangle::package_symbol(self.package, &text_of(name.text(ast)));
            self.bindings.insert(symbol, Binding::Function(mangled));
            let Some((params, ret)) = self.lowerable_signature(statement)? else {
                self.refused.insert(symbol);
                continue;
            };
            let type_parameters = statement.type_parameters(ast);
            if !type_parameters.is_empty() {
                self.generic_functions.insert(
                    symbol,
                    Rc::new(GenericSignature {
                        type_parameters: type_parameters.len(),
                        params,
                        ret,
                    }),
                );
            }
            // The function's own type, which its reads have, outside the
            // subset though its signature's types are in it.
            let own = self.checker.get_type_of_symbol(symbol);
            if let Some(refusal) = self.own_type_refusal(statement, own) {
                self.refused.insert(symbol);
                self.refused_function_types.insert(symbol, refusal);
            }
        }
        Ok(())
    }

    /// The parameters' and the result's types of the function
    /// `declaration` when its signature is in the subset, deciding nothing
    /// else and reporting nothing: its types are lowered (and kept) here,
    /// and a type limit fails at its annotation.
    fn lowerable_signature(
        &mut self,
        declaration: Node,
    ) -> Result<Option<(Vec<Type>, Type)>, CompilerFailure> {
        let ast = self.ast;
        let parameters = declaration.parameters(ast);
        if !self.header_is_lowerable(declaration)
            || !parameters
                .iter()
                .all(|parameter| parameter_is_lowerable(ast, parameter))
        {
            return Ok(None);
        }
        let mut lowerable = true;
        for type_parameter in declaration.type_parameters(ast).iter() {
            if let Some(constraint) = present(type_parameter.constraint(ast)) {
                let bound = self.checker.get_type_from_type_node(constraint);
                // Lowered here for its type limit, which fails at the
                // bound. One outside the subset is refused where the
                // function is lowered; no call reads it.
                self.signature_type(bound, type_parameter, Some(constraint))?;
            }
        }
        let mut params = Vec::with_capacity(parameters.len());
        for parameter in parameters.iter() {
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            let declared = self.checker.get_type_of_symbol(symbol);
            match self.signature_type(declared, parameter, present(parameter.type_(ast)))? {
                Some(ty) => params.push(ty),
                None => lowerable = false,
            }
        }
        let signature = self.checker.get_signature_from_declaration(declaration);
        let return_type = self.checker.get_return_type_of_signature(signature);
        let ret = self.signature_type(return_type, declaration, return_site(ast, declaration))?;
        Ok(match ret {
            Some(ret) if lowerable => Some((params, ret)),
            _ => None,
        })
    }

    /// Why `own`, the type of the function `declaration` whose signature is
    /// in the subset, is not a function type the subset has, if it is not:
    /// it has a property (an expando, `f.x = 1`), a parameter that is not
    /// required (a `void` one) or a type predicate. Decided from its shape,
    /// never by lowering it: its size is met where it is read.
    fn own_type_refusal(&mut self, declaration: Node, own: TypeId) -> Option<OwnType> {
        let ast = self.ast;
        let signature = self.checker.get_signature_from_declaration(declaration);
        let required = usize::try_from(self.checker.get_min_argument_count(signature)).ok();
        let parameters = declaration.parameters(ast);
        if !self.checker.get_properties_of_type(own).is_empty()
            || required != Some(parameters.len())
            || self.checker.get_type_predicate_of_signature(signature) != TypePredicateId::NIL
        {
            return Some(OwnType::Outside(own));
        }
        None
    }

    /// `t`, a type of a signature written at `annotation` of `node`,
    /// lowered when it is in the subset; its type limit fails there.
    fn signature_type(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Result<Option<Type>, CompilerFailure> {
        match self.lower_type(t) {
            Ok(lowered) => Ok(lowered),
            Err(exceeded) => {
                let at = annotation.unwrap_or(node);
                let span = self
                    .files
                    .span(self.root, self.token_start(at), at.end(self.ast))?;
                Err(exceeded.into_failure(Some(span)))
            }
        }
    }

    /// Whether the function `declaration` has a name, a body, and no
    /// modifier or `*`, and each of its type parameters is a name. (The
    /// `*` is a defence: a generator does not check without the iterator
    /// types the prelude lacks.)
    fn header_is_lowerable(&self, declaration: Node) -> bool {
        let ast = self.ast;
        // A defence: a function declaration has a name at the top level.
        declaration.name(ast).is_some()
            && declaration.body(ast).is_some()
            && declaration.modifiers(ast).nodes(ast).is_empty()
            && declaration.asterisk_token(ast).is_nil()
            && declaration
                .type_parameters(ast)
                .iter()
                .all(|parameter| type_parameter_is_lowerable(ast, parameter))
    }

    /// The type parameters of the function `declaration` with their
    /// bounds.
    fn lower_generics(&mut self, declaration: Node) -> Step<GenericParameters> {
        let ast = self.ast;
        let mut generics = GenericParameters::default();
        for type_parameter in declaration.type_parameters(ast).iter() {
            let name = text_of(type_parameter.name(ast).text(ast));
            if let Some(constraint) = present(type_parameter.constraint(ast)) {
                let bound_id = self.checker.get_type_from_type_node(constraint);
                let bound =
                    self.lower_annotated_type_at(bound_id, type_parameter, Some(constraint))?;
                generics.constraints.insert(name.clone(), bound);
            }
            generics.names.push(name);
        }
        Ok(generics)
    }

    /// Runs `step`; a refused construct lets the walk go on.
    fn go_on(&mut self, step: impl FnOnce(&mut Self) -> Step<()>) -> Result<(), CompilerFailure> {
        match step(self) {
            Ok(()) | Err(Stop::Refused) => Ok(()),
            Err(Stop::Failed(failure)) => Err(failure),
        }
    }

    /// One statement of the script's top level, but a function.
    fn lower_top_level(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        match statement.kind(ast) {
            SyntaxKind::VariableStatement => self.lower_globals(statement),
            SyntaxKind::ImportDeclaration => self.lower_import(statement),
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => self.lower_type_declaration(statement),
            _ => {
                for lowered in self.lower_statement(statement)? {
                    self.typed_ast.top_level_statements.push(lowered);
                }
                Ok(())
            }
        }
    }

    /// A top-level function declaration.
    fn lower_function(&mut self, declaration: Node) -> Step<TypedFunction> {
        let ast = self.ast;
        let name = declaration.name(ast);
        if !self.header_is_lowerable(declaration) {
            return Err(self.refuse_kind(declaration));
        }
        self.refuse_documented(declaration)?;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        match self.refused_function_types.get(&symbol).copied() {
            Some(OwnType::Outside(own)) => return Err(self.refuse_type(name, own)),
            None => {}
        }
        let Some(Binding::Function(mangled)) = self.bindings.get(&symbol).cloned() else {
            return Err(self.refuse_kind(declaration));
        };
        let signature = self.checker.get_signature_from_declaration(declaration);
        let generics = self.lower_generics(declaration)?;
        // The parameters' scope, around the body's.
        self.enter_scope();
        let lowered = self.lower_signature_and_body(declaration, signature);
        self.leave_scope();
        let (params, return_type, body) = lowered?;
        Ok(TypedFunction {
            name: self.ident(name)?,
            mangled_name: mangled,
            generics,
            params,
            return_type,
            type_predicate: None,
            body,
            doc: None,
            span: self.span(declaration)?,
        })
    }

    /// The parameters, the result's type and the body of the top-level
    /// function `declaration`, of the signature `signature`.
    fn lower_signature_and_body(
        &mut self,
        declaration: Node,
        signature: crate::prelude::SignatureId,
    ) -> Step<(Vec<TypedParam>, Type, StmtId)> {
        let ast = self.ast;
        let body = declaration.body(ast);
        let mut params = Vec::new();
        for parameter in declaration.parameters(ast).iter() {
            params.push(self.lower_parameter(parameter)?);
        }
        let return_type = self.checker.get_return_type_of_signature(signature);
        let return_type =
            self.lower_annotated_type_at(return_type, declaration, return_site(ast, declaration))?;
        self.collect_shapes(&return_type);
        self.in_function = true;
        self.current_function = Some(declaration);
        // The body is a level of the typed tree too.
        self.enter(body)?;
        let lowered_body = self.lower_block(body);
        self.leave();
        self.in_function = false;
        self.current_function = None;
        Ok((params, return_type, lowered_body?))
    }

    /// A parameter: a name and a type, nothing optional, defaulted, rest
    /// or destructured. It is a local of its function from here on.
    fn lower_parameter(&mut self, parameter: Node) -> Step<TypedParam> {
        let ast = self.ast;
        let name = parameter.name(ast);
        if !parameter_is_lowerable(ast, parameter) {
            return Err(self.refuse_kind(parameter));
        }
        let symbol = self.checker.get_symbol_of_declaration(parameter);
        let declared = self.checker.get_type_of_symbol(symbol);
        let ty =
            self.lower_annotated_type_at(declared, parameter, present(parameter.type_(ast)))?;
        let name = self.ident(name)?;
        self.collect_shapes(&ty);
        self.typed_ast.authored_parameter_types.insert(
            (name.span.file.0, name.span.start, name.span.end),
            ty.clone(),
        );
        let scope = self.current_scope();
        self.bindings
            .insert(symbol, Binding::Local(ty.clone(), scope));
        Ok(TypedParam {
            name,
            optional: false,
            ty,
            boxed: false,
            rest: false,
            default: None,
        })
    }

    /// A top-level `let` or `const` statement: each declarator a global, its
    /// initializer an `AssignGlobal` of the top-level statements.
    fn lower_globals(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let list = statement.declaration_list(ast);
        let kind = binding_kind(ast, list).ok_or_else(|| self.refuse_kind(statement))?;
        if !statement.modifiers(ast).nodes(ast).is_empty() {
            return Err(self.refuse_kind(statement));
        }
        self.refuse_documented(statement)?;
        for declaration in list.declarations(ast).nodes(ast).iter() {
            // The `AssignGlobal` is a level of the typed tree.
            self.enter(declaration)?;
            let lowered = self.lower_declarator(declaration);
            self.leave();
            let (name, symbol, ty, value) = lowered?;
            let span = self.span(declaration)?;
            self.collect_shapes(&ty);
            let mangled = mangle::package_symbol(self.package, &name.name);
            if kind == GlobalKind::Let {
                self.typed_ast
                    .rebindable_globals
                    .insert(mangled.clone(), name.name.clone());
            }
            self.typed_ast.globals.push(TypedGlobal {
                name: name.clone(),
                mangled_name: mangled.clone(),
                ty: ty.clone(),
                kind,
                doc: None,
                span,
            });
            let assignment = self.push_stmt(
                TypedStmtKind::AssignGlobal {
                    ident: name,
                    mangled: mangled.clone(),
                    target_ty: ty.clone(),
                    value,
                },
                span,
            )?;
            self.typed_ast.top_level_statements.push(assignment);
            self.bindings.insert(symbol, Binding::Global(mangled, ty));
        }
        Ok(())
    }

    /// A declarator of a `let` or `const`: an identifier, an initializer,
    /// maybe an annotation. Gives its name, symbol, declared type and the
    /// lowered initializer.
    pub(super) fn lower_declarator(
        &mut self,
        declaration: Node,
    ) -> Step<(Ident, SymbolId, Type, ExprId)> {
        let ast = self.ast;
        let name = declaration.name(ast);
        let initializer = declaration.initializer(ast);
        if name.kind(ast) != SyntaxKind::Identifier
            || initializer.is_nil()
            // A defence: `!` with an initializer is the pin's error (TS1263).
            || declaration.exclamation_token(ast).is_some()
        {
            return Err(self.refuse_kind(declaration));
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declared = self.checker.get_type_of_symbol(symbol);
        // In source order: an annotation, then the initializer. Without one
        // the declared type comes from the initializer and is located there,
        // after it, so a name a refused declaration declares is no new error.
        let (ty, value) = match present(declaration.type_(ast)) {
            Some(annotation) => {
                let ty = self.lower_annotated_type_at(declared, declaration, Some(annotation))?;
                (ty, self.lower_expression(initializer)?.0)
            }
            None => {
                let (value, _) = self.lower_expression(initializer)?;
                let ty = self.lower_annotated_type_at(declared, declaration, Some(initializer))?;
                (ty, value)
            }
        };
        Ok((self.ident(name)?, symbol, ty, value))
    }

    /// An import of a package of the compile (`import { f } from "pkg"`,
    /// `import * as p from "pkg"`, `import p from "pkg"`, and the two that
    /// bind nothing, `import {} from "pkg"` and `import "pkg"`): no
    /// statement, and the package among the tree's `imported_packages`.
    /// Its names are read through their declarations (`declared`). An
    /// import of prelude namespaces from a specifier that names nothing
    /// binds the globals (row `prelude-import-noop`) and imports no
    /// package. An import of a relative module is a package test's
    /// (INT-007).
    fn lower_import(&mut self, statement: Node) -> Step<()> {
        let ast = self.ast;
        let specifier = statement.module_specifier(ast);
        // A defence: the pin reports import attributes (TS2823) and a
        // specifier that is no string (TS1141).
        if statement.attributes(ast).is_some() || specifier.kind(ast) != SyntaxKind::StringLiteral {
            return Err(self.refuse_kind(statement));
        }
        let package = crate::sources::literal_text(specifier.text(ast));
        if submilli_front_end::source::is_relative_specifier(&package) {
            return Err(self.refuse(statement, "an import of a relative module"));
        }
        if self.library.is_package(&package) {
            self.typed_ast.imported_packages.insert(package);
        }
        Ok(())
    }

    /// The script's package.
    pub(super) fn package_name(&self) -> &str {
        self.package
    }

    /// The signature of the script's generic function `symbol`.
    pub(super) fn generic_function(&self, symbol: SymbolId) -> Option<Rc<GenericSignature>> {
        self.generic_functions.get(&symbol).cloned()
    }

    /// Adds the shapes of `ty`, the type of an expression or of a
    /// declaration at `span`, to the tree's `shapes`: the anonymous
    /// structural types (arrays, tuples, objects, unions) the back end
    /// needs a representation of, each once, in the order they are first
    /// met, from the types upstream collects them from (`infer/shapes.rs`:
    /// the globals', the parameters' and results', the local
    /// declarations' and every expression's). A structural type met
    /// before brought its shapes and those of the types it holds, so it
    /// is not walked again.
    pub(super) fn collect_shapes(&mut self, ty: &Type) {
        let mut pending = vec![ty];
        while let Some(ty) = pending.pop() {
            if is_shaped(ty) {
                // Asked before anything of the type is copied.
                if self.shaped.contains(ty) {
                    continue;
                }
                if let Some(shape) = Shape::from_type(ty) {
                    self.typed_ast.shapes.push(shape);
                }
                self.shaped.insert(ty.clone());
            }
            match ty {
                // A function's predicate and an index signature's key are
                // no values of the tree.
                Type::Function { params, ret, .. } => {
                    pending.extend(params.iter());
                    pending.push(ret);
                }
                Type::Object {
                    fields,
                    index,
                    more_indexes,
                } => {
                    pending.extend(fields.values().map(|field| &field.ty));
                    pending.extend(
                        submilli_front_end::stored_index_signatures(index, more_indexes)
                            .map(|index| index.value.as_ref()),
                    );
                }
                _ => submilli_front_end::type_size::for_each_child(ty, |child| {
                    pending.push(child);
                }),
            }
        }
    }

    /// Registers the local `symbol`, declared in the current scope, with
    /// its declared type.
    pub(super) fn bind_local(&mut self, symbol: SymbolId, ty: Type) {
        let scope = self.current_scope();
        self.bindings.insert(symbol, Binding::Local(ty, scope));
    }

    /// What the reference resolved to `symbol` names, if the subset can
    /// name it.
    pub(super) fn binding(&self, symbol: SymbolId) -> Option<&Binding> {
        self.bindings.get(&symbol)
    }

    /// Whether `symbol` is declared by a refused statement.
    pub(super) fn is_refused(&self, symbol: SymbolId) -> bool {
        self.refused.contains(&symbol)
    }

    /// The stop of a construct refused for a declaration of the script
    /// that was refused: no error of its own, the declaration's is the
    /// root.
    pub(super) fn refused_elsewhere(&mut self) -> Stop {
        self.note_rooted_elsewhere();
        Stop::Refused
    }

    /// Notes that a construct was refused for a declaration of the script
    /// that was refused, with that declaration's error as its root.
    pub(super) fn note_rooted_elsewhere(&mut self) {
        self.rooted_elsewhere = self.rooted_elsewhere.saturating_add(1);
    }

    /// The count of constructs refused without an error of their own
    /// ([`note_rooted_elsewhere`](Self::note_rooted_elsewhere)).
    pub(super) fn rooted_elsewhere(&self) -> usize {
        self.rooted_elsewhere
    }

    /// Takes back `count` constructs refused without an error of their
    /// own: those of a declaration that was built again and stood.
    pub(super) fn take_back_rooted_elsewhere(&mut self, count: usize) {
        self.rooted_elsewhere = self.rooted_elsewhere.saturating_sub(count);
    }

    /// The count of errors reported so far.
    pub(super) fn errors_reported(&self) -> usize {
        self.refusals.len()
    }

    /// Notes that `symbol` is declared by a refused declaration.
    pub(super) fn refuse_symbol(&mut self, symbol: SymbolId) {
        self.refused.insert(symbol);
    }

    /// Notes the names the refused `statement` declares: each declarator of
    /// a `let`, `const` or `var` (each name of a destructuring pattern),
    /// each binding of an import, or the declaration's own name.
    pub(super) fn refuse_declarations(&mut self, statement: Node) {
        let ast = self.ast;
        let mut pending: Vec<Node> = match statement.kind(ast) {
            SyntaxKind::VariableStatement => statement
                .declaration_list(ast)
                .declarations(ast)
                .nodes(ast)
                .iter()
                .collect(),
            SyntaxKind::ImportDeclaration => import_bindings(ast, statement),
            _ => vec![statement],
        };
        // A work list: a pattern nests as deep as the parser allows.
        while let Some(declaration) = pending.pop() {
            if !is_declaration(ast, declaration) || declaration.name(ast).is_nil() {
                continue;
            }
            let name = declaration.name(ast);
            if matches!(
                name.kind(ast),
                SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
            ) {
                pending.extend(name.elements(ast).iter());
                continue;
            }
            let symbol = self.checker.get_symbol_of_declaration(declaration);
            if symbol.is_some() {
                self.refused.insert(symbol);
            }
        }
    }

    // ------------------------------------------------------------------
    // Nodes, spans and names
    // ------------------------------------------------------------------

    /// The start of `node`'s first token. Memoized by the node's start:
    /// the nodes of a left-deep chain share it, and each would rescan the
    /// trivia before it.
    pub(super) fn token_start(&self, node: Node) -> i32 {
        let pos = node.pos(self.ast);
        if let Some(start) = self.token_starts.get(pos) {
            return start;
        }
        let start = get_token_pos_of_node(self.ast, node, self.root, false);
        self.token_starts.insert(pos, start);
        start
    }

    /// The contract's span of `node`, from its first token to its end.
    pub(super) fn span(&self, node: Node) -> Step<Span> {
        Ok(self
            .files
            .span(self.root, self.token_start(node), node.end(self.ast))?)
    }

    /// The identifier `node` as the contract's `Ident`.
    pub(super) fn ident(&self, node: Node) -> Step<Ident> {
        Ok(Ident {
            name: text_of(node.text(self.ast)),
            span: self.span(node)?,
        })
    }

    pub(super) fn push_expr(&mut self, kind: TypedExprKind, span: Span, ty: Type) -> Step<ExprId> {
        // The tree's `runtime_type_tests` hold a test for the type of every
        // expression, which the back end reads where it tests a value.
        self.record_runtime_type_test(&ty, span)?;
        self.collect_shapes(&ty);
        self.typed_ast
            .try_push_expr(TypedExpr { kind, span, ty })
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))
    }

    pub(super) fn push_stmt(&mut self, kind: TypedStmtKind, span: Span) -> Step<StmtId> {
        if let TypedStmtKind::Let { ty, .. } | TypedStmtKind::Const { ty, .. } = &kind {
            self.collect_shapes(ty);
        }
        self.typed_ast
            .try_push_stmt(TypedStmt { kind, span })
            .map_err(|error| Stop::Failed(error.into_compiler_failure(CompilerStage::Infer)))
    }

    /// One more level of the typed tree at `node`: past `MAX_TYPED_HEIGHT`,
    /// the limit, at the start of `node`. It bounds this walk's recursion,
    /// which takes a level per node of the typed tree, and the
    /// validator's; the measure and the number are the contract's
    /// (`tree_height::check_typed`).
    pub(super) fn enter(&mut self, node: Node) -> Step<()> {
        if self.depth >= MAX_TYPED_HEIGHT {
            let span = self.span(node)?;
            return Err(Stop::Failed(CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: Some(Span {
                    end: span.start,
                    ..span
                }),
                message: format!(
                    "lowered expression nesting exceeds the compiler limit of {MAX_TYPED_HEIGHT} levels"
                ),
                help: vec![
                    "split long operator chains, template literals or spreads into intermediate declarations"
                        .into(),
                ],
            }));
        }
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    pub(super) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    // ------------------------------------------------------------------
    // Refusals (STC0025, D-157)
    // ------------------------------------------------------------------

    /// Records the STC0025 error of `construct` at `node` and stops its
    /// walk.
    pub(super) fn refuse(&mut self, node: Node, construct: &str) -> Stop {
        match super::not_lowered(self.files, self.root, node, construct) {
            Ok(diagnostic) => {
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// [`refuse`](Self::refuse) with a `note`, at the construct, of the facts
    /// behind it.
    pub(super) fn refuse_with_note(&mut self, node: Node, construct: &str, note: String) -> Stop {
        match super::not_lowered(self.files, self.root, node, construct) {
            Ok(mut diagnostic) => {
                diagnostic.notes.push((diagnostic.span, note));
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// [`refuse`](Self::refuse) naming `node`'s syntax kind.
    pub(super) fn refuse_kind(&mut self, node: Node) -> Stop {
        let construct = super::kind_phrase(node.kind(self.ast));
        self.refuse(node, &construct)
    }

    /// [`refuse`](Self::refuse) naming the checker's type `t`. A type that
    /// names a type the script declares is no new error: the declaration's
    /// statement is refused, and its error is the root.
    pub(super) fn refuse_type(&mut self, node: Node, t: TypeId) -> Stop {
        let outside = self.outside(t);
        self.refuse_type_outside(node, t, outside)
    }

    /// [`refuse_type`](Self::refuse_type) of `t`, which is outside the
    /// subset as `outside` says.
    pub(super) fn refuse_type_outside(
        &mut self,
        node: Node,
        t: TypeId,
        outside: super::types::Outside,
    ) -> Stop {
        match outside {
            super::types::Outside::ScriptDeclaration => {
                self.note_rooted_elsewhere();
                return Stop::Refused;
            }
            super::types::Outside::Unsupplied(placeholder) => {
                if let Some(stop) = self.refuse_unsupplied(node, placeholder) {
                    return stop;
                }
            }
            super::types::Outside::Circular(placeholder) => {
                if let Some(stop) = self.refuse_circular(node, placeholder) {
                    return stop;
                }
            }
            super::types::Outside::Unexpressed => {}
        }
        let construct = format!("the type `{}`", self.type_text(t));
        self.refuse(node, &construct)
    }

    /// The error at `node` of a type that names the type `placeholder`
    /// stands for, which no supplied package declares (I-048): the type's
    /// own name and its package, which the host must supply. `None` where
    /// the placeholder stands for no such type.
    fn refuse_unsupplied(&mut self, node: Node, placeholder: SymbolId) -> Option<Stop> {
        let names = self.unsupplied_names(placeholder)?;
        Some(self.refuse_unsupplied_type(node, &names))
    }

    /// The error at `node` of a type that no supplied package declares
    /// (I-048), whose own name and package's `names` are, as a message
    /// quotes them.
    pub(super) fn refuse_unsupplied_type(&mut self, node: Node, names: &(String, String)) -> Stop {
        let (own, package) = names;
        let construct = format!("the type `{own}` of the package `{package}`");
        match super::not_lowered(self.files, self.root, node, &construct) {
            Ok(mut diagnostic) => {
                diagnostic.message = format!(
                    "{construct} cannot be compiled: the declaration of `{package}` was not supplied"
                );
                diagnostic.help = vec![format!(
                    "the host must supply the declaration of `{package}` with the packages that use its types; no change of the script supplies it"
                )];
                self.refusals.push(diagnostic);
                Stop::Refused
            }
            Err(failure) => Stop::Failed(failure),
        }
    }

    /// The error at `node` of a type that names the circular alias that
    /// `placeholder` stands for (an alias whose body names itself where
    /// TypeScript resolves it at once, TS2456 in the rendered
    /// declaration): TypeScript reads it as `any`, which has no type in
    /// the tree (row `any-ban`). `None` where the placeholder stands for
    /// no such alias.
    fn refuse_circular(&mut self, node: Node, placeholder: SymbolId) -> Option<Stop> {
        let name = text_of(self.ast.names.text(&self.checker.sym(placeholder).name));
        let (own, package) = self
            .library
            .circular(&name)
            .and_then(super::declared::quoted_names)?;
        let construct = format!("the type `{own}` of the package `{package}`");
        Some(
            match super::not_lowered(self.files, self.root, node, &construct) {
                Ok(mut diagnostic) => {
                    diagnostic.message = format!(
                        "{construct} cannot be compiled: it is an alias that refers to itself, which TypeScript reads as `any`"
                    );
                    diagnostic.help = vec![format!(
                        "the declaration of `{package}` must give `{own}` a type that does not refer to itself at once; no change of the script gives it one"
                    )];
                    self.refusals.push(diagnostic);
                    Stop::Refused
                }
                Err(failure) => Stop::Failed(failure),
            },
        )
    }

    /// The names of the type that `placeholder` stands for, as a refusal
    /// quotes them: its own (the names of its namespaces before it) and
    /// its package's, each shortened. A declaration's names are as long
    /// as the declaration wrote, and a script names the type at each
    /// refused use: they are read once per placeholder.
    fn unsupplied_names(&mut self, placeholder: SymbolId) -> Option<Rc<(String, String)>> {
        if let Some(names) = self.unsupplied_names.get(&placeholder) {
            return names.clone();
        }
        let name = text_of(self.ast.names.text(&self.checker.sym(placeholder).name));
        let names = self
            .library
            .unsupplied(&name)
            .and_then(super::declared::quoted_names)
            .map(Rc::new);
        self.unsupplied_names.insert(placeholder, names.clone());
        names
    }

    /// The checker's text of the type `t`, which it shortens, for a
    /// refusal; printed once per type (a declaration's type costs its size
    /// to print, and a script names it at each refused use).
    pub(super) fn type_text(&mut self, t: TypeId) -> String {
        if let Some(text) = self.type_texts.get(&t) {
            return text.to_string();
        }
        let text = self.checker.type_to_string(t);
        self.printed_types = self.printed_types.saturating_add(1);
        self.type_texts.insert(t, Rc::from(text.as_str()));
        text
    }

    /// Stops at a declaration with a documentation comment (`/** … */`,
    /// not `/**/`) among the comments before it: the contract carries it as
    /// the declaration's `doc`, which the lowering does not fill yet
    /// (INT-025). A `/**` inside another comment is none.
    pub(super) fn refuse_documented(&mut self, declaration: Node) -> Step<()> {
        let ast = self.ast;
        let text = FileLike::Source(self.root).text(ast);
        let pos = declaration.pos(ast);
        let leading = usize::try_from(pos)
            .ok()
            .zip(usize::try_from(self.token_start(declaration)).ok())
            .and_then(|(pos, start)| text.get(pos..start))
            // The pin's scanner skips a hashbang at the start as trivia.
            .map(|trivia| {
                if pos == 0 {
                    skip_hashbang(trivia)
                } else {
                    trivia
                }
            });
        match leading {
            Some(trivia) if has_doc_comment(trivia) => {
                Err(self.refuse(declaration, "a documentation comment"))
            }
            Some(_) => Ok(()),
            None => Err(Stop::Failed(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "lowering: a declaration's leading trivia is outside its file's text"
                    .to_string(),
            })),
        }
    }
}

/// `trivia`, the start of a file, past a hashbang line (`#!…`) when it has
/// one (the pin reads one only at the very start).
fn skip_hashbang(trivia: &str) -> &str {
    match trivia.strip_prefix("#!") {
        Some(line) => line
            .find(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map_or("", |end| line.get(end..).unwrap_or("")),
        None => trivia,
    }
}

/// Where the return type of the function `declaration` is located: its
/// annotation, or its name when the type is inferred.
fn return_site(ast: &Ast, declaration: Node) -> Option<Node> {
    present(declaration.type_(ast)).or_else(|| present(declaration.name(ast)))
}

/// The declarations of the names the import `statement` binds: its default
/// name, its namespace, or each of its named imports.
fn import_bindings(ast: &Ast, statement: Node) -> Vec<Node> {
    let mut bindings = Vec::new();
    let Some(clause) = present(statement.import_clause(ast)) else {
        return bindings;
    };
    if clause.name(ast).is_some() {
        bindings.push(clause);
    }
    match present(clause.named_bindings(ast)) {
        Some(named) if named.kind(ast) == SyntaxKind::NamespaceImport => bindings.push(named),
        Some(named) => bindings.extend(named.elements(ast).iter()),
        None => {}
    }
    bindings
}

/// Whether the trivia `trivia` (whitespace and comments) holds a
/// documentation comment.
fn has_doc_comment(trivia: &str) -> bool {
    let mut rest = trivia;
    loop {
        // The pin's whitespace, which holds the byte-order mark.
        rest = rest.trim_start_matches(is_white_space_like);
        if let Some(after) = rest.strip_prefix("//") {
            rest = after
                .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                .map_or("", |end| after.get(end..).unwrap_or(""));
        } else if let Some(after) = rest.strip_prefix("/*") {
            if after.starts_with('*') && !after.starts_with("*/") {
                return true;
            }
            rest = after
                .find("*/")
                .map_or("", |end| after.get(end.saturating_add(2)..).unwrap_or(""));
        } else {
            return false;
        }
    }
}

/// `node`, a child the pin's accessor gives nil when absent, as an option.
pub(super) fn present(node: Node) -> Option<Node> {
    (!node.is_nil()).then_some(node)
}

/// Whether `parameter` is a name and a type: nothing optional, defaulted,
/// rest, destructured or modified, and no `this`.
fn parameter_is_lowerable(ast: &Ast, parameter: Node) -> bool {
    let name = parameter.name(ast);
    name.kind(ast) == SyntaxKind::Identifier
        && parameter.question_token(ast).is_nil()
        && parameter.initializer(ast).is_nil()
        && parameter.dot_dot_dot_token(ast).is_nil()
        // A defence: a parameter property is the pin's error outside a
        // constructor (TS2369).
        && parameter.modifiers(ast).nodes(ast).is_empty()
        && name.text(ast) != "this"
}

/// Whether `ty` is a structural type that has a shape (`Shape::from_type`).
fn is_shaped(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Object { .. } | Type::Array(_) | Type::Tuple(_) | Type::Union(_)
    )
}

/// Whether the type parameter `parameter` is a name. (A defence: the
/// parser gives a type parameter an identifier.) Its default and a `const`
/// modifier are the checker's: they decide a call's type arguments, which
/// the lowering reads from the call's resolved signature.
fn type_parameter_is_lowerable(ast: &Ast, parameter: Node) -> bool {
    parameter.name(ast).kind(ast) == SyntaxKind::Identifier
}

/// Whether the declaration list `list` is a `let` (`Let`) or `const`
/// (`Const`); `None` for `var`, `using` and `await using`.
pub(super) fn binding_kind(ast: &Ast, list: Node) -> Option<GlobalKind> {
    let flags = list.flags(ast) & NodeFlags::BLOCK_SCOPED;
    if flags == NodeFlags::LET {
        Some(GlobalKind::Let)
    } else if flags == NodeFlags::CONST {
        Some(GlobalKind::Const)
    } else {
        None
    }
}
