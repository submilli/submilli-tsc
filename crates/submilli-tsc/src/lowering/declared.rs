//! What a name of the global scope stands for (INT-014): the entry of a
//! package's declaration behind a checker symbol whose declaration the
//! global scope rendered (`global_scope`, its side table), and the
//! internal file's intrinsics.
//!
//! The checker resolved the name; the entry keeps what the checker cannot
//! carry and the back end needs: the mangled name, the declaring
//! interface and its dispatch, each parameter's contract type, default and
//! rest flag. Nothing here resolves a name again.
//!
//! What a use reads here is kept by what the checker's symbols share, not
//! by symbol: the checker makes a symbol of its own for every member of an
//! instantiated type and every property of a mapped type, each with the
//! declarations of the symbol it comes from. So a declaration's entry is
//! read once per declaration (its path is the names of the namespaces
//! around it, each as long as its author made it), and a list of more than
//! one declaration is walked once per list ([`DeclarationList`]): the reads
//! of a name that many declarations merge into cost its declarations once,
//! however many symbols the checker makes of it. Every walk is charged
//! to the copy budget before it is made, so a list the checker builds
//! anew for each use (a property of a union type lists the declarations
//! of each member's) is bounded too. So are a declaration's
//! parameters: what a call binds its arguments by ([`ParameterFacts`]) is
//! kept by parameter list, so a call costs its own arguments, not the
//! declaration's parameters and their types.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rustc_hash::FxHashMap;
use submilli_tsc_contract::typed_ast::Intrinsic;
use submilli_tsc_contract::{
    MethodSig, Param, PropertySig, Type, TypeKind, TypeSymbol, ValueSymbol,
};

use super::interfaces::is_structural;
use super::script::{Lowerer, Step, Stop};
use super::types::TypeLimit;
use super::validate::Arity;
use crate::ast::get_source_file_of_node;
use crate::global_scope::{
    Entry, GLOBALS_INDEX, GlobalScope, INTERNAL_INDEX, LIBRARY_DIRECTORY, Meaning, Symbol, path_of,
};
use crate::prelude::{Declarations, Node, SymbolFlags, SymbolId, SyntaxKind};
use crate::program::{self, Program};
use crate::sources::{literal_text, text_of};

/// The method of an interface that stands for its call signature
/// (`global_scope::render`, upstream's `@call`).
const CALL_MEMBER: &str = "@call";

/// The rendered files of the global scope in the program.
pub(super) struct Library<'l> {
    scope: &'l GlobalScope<'l>,
    /// The index in the scope's files of each rendered file's syntax tree.
    files: FxHashMap<Node, usize>,
    /// The entry each declaration asked for renders (`None`: nothing of
    /// the global scope). Its path is the names of the namespaces around
    /// it, each as long as its author made it, so it is looked up once
    /// per declaration, not once per use and not once per symbol.
    entries: FxHashMap<Node, Option<Entry<'l>>>,
    /// How many entries were looked up by their path.
    entry_lookups: usize,
    /// The member each declaration asked for renders.
    declared_members: FxHashMap<Node, Option<InterfaceMember<'l>>>,
    /// What each list of more than one declaration stands for: what the
    /// first of its declarations that renders something renders.
    values: FxHashMap<DeclarationList, Option<&'l ValueSymbol>>,
    interfaces: FxHashMap<DeclarationList, Option<(&'l TypeSymbol, &'l str)>>,
    members: FxHashMap<DeclarationList, Option<InterfaceMember<'l>>>,
    /// How many declarations the walks of those lists read.
    listed_declarations: usize,
    parameters: FxHashMap<ParameterList<'l>, Rc<ParameterFacts>>,
}

impl<'l> Library<'l> {
    /// The rendered files of `scope` as `program` loaded them.
    pub(super) fn new(program: &Program, scope: &'l GlobalScope<'l>) -> Self {
        let files = scope
            .files()
            .iter()
            .enumerate()
            .map(|(index, file)| {
                let path = format!("{LIBRARY_DIRECTORY}/{}", file.name);
                (program::get_source_file(program, &path), index)
            })
            .filter(|(file, _)| file.is_some())
            .collect();
        Self {
            scope,
            files,
            entries: FxHashMap::default(),
            entry_lookups: 0,
            declared_members: FxHashMap::default(),
            values: FxHashMap::default(),
            interfaces: FxHashMap::default(),
            members: FxHashMap::default(),
            listed_declarations: 0,
            parameters: FxHashMap::default(),
        }
    }

    /// How many times a declaration's entry was looked up by its path
    /// ([`Lowerer::entry`]): once per declaration of the global scope
    /// that a use reaches.
    pub(super) fn entry_lookups(&self) -> usize {
        self.entry_lookups
    }

    /// How many declarations the walks of the lists of more than one
    /// read ([`Lowerer::rendered_by`]): each list's once.
    pub(super) fn listed_declarations(&self) -> usize {
        self.listed_declarations
    }

    /// Whether `name` is a package of the compile.
    pub(super) fn is_package(&self, name: &str) -> bool {
        self.scope.submilli_scope().packages.contains(name)
    }

    /// The prelude's type `name`, when the prelude declares one.
    pub(super) fn prelude_type(&self, name: &str) -> Option<&'l TypeSymbol> {
        let path = [name.to_string()];
        match self
            .scope
            .entries()
            .at(GLOBALS_INDEX, &path, Meaning::Type)?
            .symbol
        {
            Symbol::Type(symbol) => Some(symbol),
            Symbol::Value(_) | Symbol::Namespace(_) => None,
        }
    }
}

/// A symbol's list of more than one declaration as the key of what is
/// kept about it: the list itself, not its content. The checker gives a
/// symbol it makes from another (a member of an instantiated type, a
/// property of a mapped type) the other's list, shared, so every such
/// symbol has the one key. Two keys are one when they are the same list,
/// which the key holds, so nothing else takes its place for as long as
/// the key lives; the checker copies a shared list before it writes to it.
struct DeclarationList(Declarations);

impl PartialEq for DeclarationList {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq::<[Node]>(&*self.0, &*other.0)
    }
}

impl Eq for DeclarationList {}

impl Hash for DeclarationList {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash::<[Node], H>(&*self.0, state);
    }
}

/// The declarations of a symbol.
enum Declared {
    None,
    One(Node),
    Many(DeclarationList),
}

/// A parameter list of the global scope's declarations as the key of
/// what is kept about it: the list itself, not its content. Two keys are
/// one when they are the same list of the same declaration, which the
/// borrow keeps in its place for as long as the key lives.
#[derive(Clone, Copy)]
struct ParameterList<'l>(&'l [Param]);

impl PartialEq for ParameterList<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for ParameterList<'_> {}

impl Hash for ParameterList<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.0, state);
    }
}

/// What a call reads of its callee's parameters before it reads its own
/// arguments (`calls`, upstream's `bind_param_call_args`), each a walk of
/// the parameters and of their types.
pub(super) struct ParameterFacts {
    /// How many parameters come before the rest parameter: all of them
    /// where there is none.
    pub(super) fixed: usize,
    pub(super) rest: RestParameter,
    /// The fewest arguments a call passes (upstream's
    /// `required_parameter_count`): a trailing parameter that is
    /// omittable, or whose type accepts `void`, may be left out.
    pub(super) required: usize,
    /// For each parameter, whether an argument left out of a parameter of
    /// no default is `undefined` (upstream's `synthesize_default_arg`):
    /// the parameter is optional, or its type accepts `void`.
    pub(super) undefined_when_omitted: Vec<bool>,
    /// For each parameter, whether a value of its declared type sits in
    /// the back end's erased slot at a method's boundary
    /// ([`needs_box`]).
    pub(super) boxed: Vec<bool>,
    /// Whether any parameter is boxed.
    pub(super) boxes: bool,
}

/// The rest parameter of a parameter list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RestParameter {
    None,
    /// The last parameter, of an array type whose elements a call packs.
    Packed,
    /// One a call cannot pack. Its elements' type is tested at run time
    /// (`runtime_tests`), which a type that names a declaration needs the
    /// declaration for (INT-005). A declaration that misplaces its rest
    /// parameter, or gives it a type that is no array, is read by the
    /// checker as an array parameter, which is no rest to pack.
    Unpacked,
}

impl ParameterFacts {
    /// What the validator checks a call of `params` by.
    pub(super) fn arity(&self, params: &[Param]) -> Arity {
        Arity {
            params: params.len(),
            packs_rest: self.rest == RestParameter::Packed,
        }
    }

    /// The facts of `params`, each read once.
    pub(super) fn of(params: &[Param]) -> Self {
        let fixed = params.iter().take_while(|param| !param.rest).count();
        let rest = match params.get(fixed) {
            None => RestParameter::None,
            Some(rest) => {
                let last = fixed.saturating_add(1) == params.len();
                match rest.ty.rest_element() {
                    Some(element) if last && is_structural(element) => RestParameter::Packed,
                    _ => RestParameter::Unpacked,
                }
            }
        };
        let accepts_void: Vec<bool> = params.iter().map(|param| param.ty.carries_void()).collect();
        let required = params
            .iter()
            .zip(&accepts_void)
            .rposition(|(param, accepts_void)| {
                !param.rest && !param.is_omittable() && !accepts_void
            })
            .map_or(0, |index| index.saturating_add(1));
        let undefined_when_omitted = params
            .iter()
            .zip(&accepts_void)
            .map(|(param, accepts_void)| param.optional || *accepts_void)
            .collect();
        let boxed: Vec<bool> = params.iter().map(|param| needs_box(&param.ty)).collect();
        Self {
            fixed,
            rest,
            required,
            undefined_when_omitted,
            boxes: boxed.contains(&true),
            boxed,
        }
    }
}

/// Whether a value of the declared type `ty` sits in the back end's erased
/// slot at a method's boundary (upstream's `needs_box`): `unknown`, or a
/// union. (Upstream's rule names a type parameter too: a method that has
/// one, or whose interface has, is outside the subset.)
pub(super) fn needs_box(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Unknown | Type::Union(_))
}

/// A member of an interface of the global scope.
#[derive(Clone, Copy)]
pub(super) struct InterfaceMember<'l> {
    /// The interface that declares it.
    pub(super) owner: &'l TypeSymbol,
    pub(super) kind: MemberKind<'l>,
}

#[derive(Clone, Copy)]
pub(super) enum MemberKind<'l> {
    /// A method by its name, or the call signature (`@call`).
    Method(&'l str, &'l MethodSig),
    Property(&'l PropertySig),
}

impl<'l> Lowerer<'l, '_> {
    /// The index, among the global scope's rendered files, of the file of
    /// `declaration`; `None` for a declaration of the script.
    fn library_file(&self, declaration: Node) -> Option<usize> {
        self.library
            .files
            .get(&get_source_file_of_node(self.ast, declaration))
            .copied()
    }

    /// `symbol` without the import that names it.
    fn imported(&mut self, symbol: SymbolId) -> SymbolId {
        if self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::ALIAS)
        {
            self.checker.resolve_alias(symbol)
        } else {
            symbol
        }
    }

    /// The declarations of `symbol`: none, the one, or their list.
    fn declared_by(&self, symbol: SymbolId) -> Declared {
        let declarations = &self.checker.sym(symbol).declarations;
        match &**declarations {
            [] => Declared::None,
            [declaration] => Declared::One(*declaration),
            _ => Declared::Many(DeclarationList(declarations.clone())),
        }
    }

    /// What `symbol` stands for: what the first of its declarations that
    /// renders something renders, by `of`, which reads one declaration.
    /// A symbol of one declaration costs that declaration's read, which
    /// is kept by declaration. A list of more is walked once per list,
    /// kept in `kept`, whatever number of symbols share it, and the walk
    /// is charged before it is made: the lists that symbols share are
    /// the program's own declarations, walked once each, and a list the
    /// checker builds anew for each use (a property of a union type) ends
    /// at the copy budget.
    fn rendered_by<T: Copy>(
        &mut self,
        symbol: SymbolId,
        kept: for<'a> fn(&'a mut Library<'l>) -> &'a mut FxHashMap<DeclarationList, Option<T>>,
        of: fn(&mut Self, Node) -> Option<T>,
    ) -> Result<Option<T>, TypeLimit> {
        let list = match self.declared_by(symbol) {
            Declared::None => return Ok(None),
            Declared::One(declaration) => return Ok(of(self, declaration)),
            Declared::Many(list) => list,
        };
        if let Some(rendered) = kept(&mut self.library).get(&list) {
            return Ok(*rendered);
        }
        self.charge_listed_declarations(list.0.len())?;
        let mut rendered = None;
        for declaration in list.0.iter() {
            self.library.listed_declarations = self.library.listed_declarations.saturating_add(1);
            rendered = of(self, *declaration);
            if rendered.is_some() {
                break;
            }
        }
        kept(&mut self.library).insert(list, rendered);
        Ok(rendered)
    }

    /// `limited`, or the failure at `at` of the limit it met.
    fn within_limits<T>(&self, at: Node, limited: Result<T, TypeLimit>) -> Step<T> {
        match limited {
            Ok(value) => Ok(value),
            Err(exceeded) => {
                let span = self.span(at)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// The entry that `declaration` renders; `None` for a declaration of
    /// the script, and for a node that declares no named entry. Read once
    /// per declaration.
    fn entry(&mut self, declaration: Node) -> Option<Entry<'l>> {
        let file = self.library_file(declaration)?;
        if let Some(entry) = self.library.entries.get(&declaration) {
            return *entry;
        }
        let entry = match path_of(self.ast, declaration) {
            Some((path, meaning)) => {
                self.library.entry_lookups = self.library.entry_lookups.saturating_add(1);
                self.library
                    .scope
                    .entries()
                    .at(file, &path, meaning)
                    .copied()
            }
            None => None,
        };
        self.library.entries.insert(declaration, entry);
        entry
    }

    /// The value (a function, a `let` or a `const`) of a package or of one
    /// of its namespaces that `symbol`, named at `at`, is, from its
    /// rendered declaration.
    pub(super) fn declared_value(
        &mut self,
        at: Node,
        symbol: SymbolId,
    ) -> Step<Option<&'l ValueSymbol>> {
        let symbol = self.imported(symbol);
        let value = self.rendered_by(symbol, |library| &mut library.values, Self::rendered_value);
        self.within_limits(at, value)
    }

    /// The value that `declaration`, a variable or a function of a
    /// rendered file, renders.
    fn rendered_value(&mut self, declaration: Node) -> Option<&'l ValueSymbol> {
        match self.entry(declaration)?.symbol {
            Symbol::Value(value) => Some(value),
            Symbol::Type(_) | Symbol::Namespace(_) => None,
        }
    }

    /// The type of the global scope that `declaration` renders, with the
    /// package that declares it. Its readers take an interface's members
    /// from it and nothing from a type of another kind.
    fn declared_type(&mut self, declaration: Node) -> Option<(&'l TypeSymbol, &'l str)> {
        let entry = self.entry(declaration)?;
        match entry.symbol {
            Symbol::Type(symbol) => Some((symbol, entry.package)),
            Symbol::Value(_) | Symbol::Namespace(_) => None,
        }
    }

    /// The type of the global scope that the type symbol `symbol` names,
    /// with its package: an interface, for the readers that go on
    /// (`interfaces`, which builds the runtime test of an interface only).
    pub(super) fn interface_of(
        &mut self,
        symbol: SymbolId,
    ) -> Result<Option<(&'l TypeSymbol, &'l str)>, TypeLimit> {
        self.rendered_by(
            symbol,
            |library| &mut library.interfaces,
            Self::declared_type,
        )
    }

    /// The method or property of an interface of the global scope that
    /// the member `symbol`, named at `at`, is.
    pub(super) fn interface_member(
        &mut self,
        at: Node,
        symbol: SymbolId,
    ) -> Step<Option<InterfaceMember<'l>>> {
        let member = self.rendered_by(
            symbol,
            |library| &mut library.members,
            Self::declared_member,
        );
        self.within_limits(at, member)
    }

    /// The member that `declaration`, a method, property or call signature
    /// of a rendered interface, renders; read once per declaration.
    pub(super) fn declared_member(&mut self, declaration: Node) -> Option<InterfaceMember<'l>> {
        // A declaration of the script renders nothing.
        self.library_file(declaration)?;
        if let Some(member) = self.library.declared_members.get(&declaration) {
            return *member;
        }
        let member = self.rendered_member(declaration);
        self.library.declared_members.insert(declaration, member);
        member
    }

    fn rendered_member(&mut self, declaration: Node) -> Option<InterfaceMember<'l>> {
        let ast = self.ast;
        // The interface that holds the member: its entry is found by its
        // name, once per declaration ([`entry`](Self::entry)), not once
        // per member.
        let (owner, _) = self.declared_type(declaration.parent(ast))?;
        let TypeKind::Interface {
            methods,
            properties,
            ..
        } = &owner.kind
        else {
            return None;
        };
        let kind = match declaration.kind(ast) {
            SyntaxKind::CallSignature => {
                let (name, sig) = methods.get_key_value(CALL_MEMBER)?;
                MemberKind::Method(name, sig)
            }
            SyntaxKind::MethodSignature => {
                let (name, sig) = methods.get_key_value(&member_name(ast, declaration)?)?;
                MemberKind::Method(name, sig)
            }
            SyntaxKind::PropertySignature => {
                MemberKind::Property(properties.get(&member_name(ast, declaration)?)?)
            }
            _ => return None,
        };
        Some(InterfaceMember { owner, kind })
    }

    /// What a call binds its arguments by, of the parameters `params` of a
    /// declaration of the global scope; read once per declaration.
    pub(super) fn parameter_facts(&mut self, params: &'l [Param]) -> Rc<ParameterFacts> {
        Rc::clone(
            self.library
                .parameters
                .entry(ParameterList(params))
                .or_insert_with(|| Rc::new(ParameterFacts::of(params))),
        )
    }

    /// The intrinsic that `symbol` is: `assert`, or a member of `JSON`,
    /// which the internal file declares (`global_scope::internal`).
    pub(super) fn intrinsic(&self, symbol: SymbolId) -> Option<Intrinsic> {
        let ast = self.ast;
        let declaration = *self.checker.sym(symbol).declarations.first()?;
        if self.library_file(declaration)? != INTERNAL_INDEX {
            return None;
        }
        let name = declaration.name(ast);
        // A defence: the internal file names each declaration by an
        // identifier.
        if name.is_nil() || name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        match declaration.kind(ast) {
            SyntaxKind::FunctionDeclaration => Intrinsic::from_name(name.text(ast)),
            SyntaxKind::PropertySignature => {
                // `declare const JSON: { … }`: the type literal's variable.
                // (A defence: the internal file declares no other `parse`
                // or `stringify`.)
                let literal = declaration.parent(ast);
                let variable = literal.parent(ast);
                let of_json = literal.kind(ast) == SyntaxKind::TypeLiteral
                    && variable.kind(ast) == SyntaxKind::VariableDeclaration
                    && variable.name(ast).kind(ast) == SyntaxKind::Identifier
                    && variable.name(ast).text(ast) == "JSON";
                match name.text(ast) {
                    "parse" if of_json => Some(Intrinsic::JsonParse),
                    "stringify" if of_json => Some(Intrinsic::JsonStringify),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// The name a rendered member declares: an identifier, or the string a
/// name no identifier spells is written as (`global_scope::names`).
fn member_name(ast: &crate::ast::Ast, declaration: Node) -> Option<String> {
    let name = declaration.name(ast);
    match name.kind(ast) {
        SyntaxKind::Identifier => Some(text_of(name.text(ast))),
        SyntaxKind::StringLiteral => Some(literal_text(name.text(ast))),
        _ => None,
    }
}
