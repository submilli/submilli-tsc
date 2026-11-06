//! Symbols of a file: their creation, declaration into tables, private names and
//! the container chain.

use crate::binder::work;
use crate::prelude::*;

impl<'a> Binder<'a> {
    // Go: binder/binder.go:132 newSymbol
    pub fn new_symbol(&mut self, flags: SymbolFlags, name: Name) -> SymbolId {
        self.symbol_count = self.symbol_count.saturating_add(1);
        self.symbols.new_symbol(flags, name)
    }

    /**
     * Declares a Symbol for the node and adds it to symbols. Reports errors for conflicting identifier names.
     * @param symbolTable - The symbol table which node will be added to.
     * @param parent - node's parent declaration.
     * @param node - The declaration to be added to the symbol table
     * @param includes - The SymbolFlags that node has in addition to its declaration type (eg: export, ambient, etc.)
     * @param excludes - The flags which node cannot be declared alongside in a symbol table. Used to report forbidden declarations.
     */
    // Go: binder/binder.go:148 declareSymbol
    // Go: binder/binder.go:152 declareSymbolEx
    pub fn declare_symbol(
        &mut self,
        symbol_table: SymbolTable,
        parent: SymbolId,
        node: Node,
        includes: SymbolFlags,
        excludes: SymbolFlags,
    ) -> SymbolId {
        // PERF: query Q7-3. The node data is looked up once here, and the
        // field reads below (modifiers, name) use it. The reads and their
        // order are the same as Go's.
        let data = parsed_node_data(self.ast, node);
        self.ast.debug_ensure(
            || !has_dynamic_name_in(self.ast, node, data),
            "declareSymbol of a declaration with a dynamic name",
        );
        // PERF: parsefast1 item 2. The kind is read once (Go reads `Kind`).
        let kind = node.kind(self.ast);
        // Go `ast.IsExportSpecifier(node)` (binder.go:153), inline. Its kind
        // at pin fed0bf24149f:
        // Go: ast/ast_generated.go:3015 IsExportSpecifier
        let is_default_export =
            has_syntactic_modifier_in(self.ast, node, data, ModifierFlags::DEFAULT)
                || kind == SyntaxKind::ExportSpecifier
                    && module_export_name_is_default(self.ast, node.name_in(self.ast, data));
        // The exported symbol for an export default function/class node is always named "default"
        let name: Name = if is_default_export && parent.is_some() {
            Name::DEFAULT
        } else {
            self.get_declaration_name_of_kind(node, kind, data)
        };
        let mut symbol: SymbolId;
        if name == Name::INTERNAL_MISSING {
            symbol = self.new_symbol(SymbolFlags::NONE, Name::INTERNAL_MISSING);
        } else {
            // Check and see if the symbol table already has a symbol with this name.  If not,
            // create a new symbol with this name and add it to the table.  Note that we don't
            // give the new symbol any flags *yet*.  This ensures that it will not conflict
            // with the 'excludes' flags we pass in.
            //
            // If we do get an existing symbol, see if it conflicts with the new symbol we're
            // creating.  For example, a 'var' symbol and a 'class' symbol will conflict within
            // the same symbol table.  If we have a conflict, report the issue on each
            // declaration we have for this symbol, and then create a new symbol for this
            // declaration.
            //
            // If we created a new symbol, either because we didn't have a symbol with this name
            // in the symbol table, or we conflicted with an existing symbol, then just add this
            // node as the sole declaration of the new symbol.
            //
            // Otherwise, we'll be merging into a compatible existing symbol (for example when
            // you have multiple 'vars' with the same name in the same container).  In this case
            // just add this node into the declarations list of the symbol.
            //
            // PERF: one table lookup finds the symbol and the slot to store
            // a new one; `new_symbol` does not change tables.
            let (found, slot) = self.symbols.get_slot(symbol_table, &name);
            symbol = found;
            if symbol.is_nil() {
                // Go `newSymbol(SymbolFlagsNone, name)`, the table write,
                // `addDeclarationToSymbol` and the parent write below, in one
                // symbol write.
                symbol = self.new_declared_symbol(name, SymbolFlags::NONE, node, includes, parent);
                self.symbols.set_slot(slot, symbol);
                return symbol;
            } else if self.sym(symbol).flags.intersects(excludes) {
                let symbol_flags = self.sym(symbol).flags;
                if !(includes.intersects(SymbolFlags::VARIABLE)
                    && symbol_flags.intersects(SymbolFlags::ASSIGNMENT)
                    || includes.intersects(SymbolFlags::ASSIGNMENT)
                        && symbol_flags.intersects(SymbolFlags::VARIABLE))
                {
                    // Assignment declarations are allowed to merge with variables, no matter what other flags they have.
                    // One diagnostic for each earlier declaration and one for this one: charged
                    // before they are made, as they hold memory (`conflict_diagnostic_units`);
                    // past the allowance none is made, and the program ends in the limit.
                    if work::charge(
                        self.ast,
                        self.conflict_diagnostic_units(node, symbol, is_default_export),
                    ) {
                        self.report_conflicting_declarations(
                            node,
                            data,
                            symbol,
                            symbol_flags,
                            includes,
                            is_default_export,
                        );
                    }
                    // When get or set accessor conflicts with a non-accessor or an accessor of a different kind, we mark
                    // the symbol as a full accessor such that all subsequent declarations are considered conflicting. This
                    // for example ensures that a get accessor followed by a non-accessor followed by a set accessor with the
                    // same name are all marked as duplicates.
                    let symbol_flags = self.sym(symbol).flags;
                    if symbol_flags.intersects(SymbolFlags::ACCESSOR)
                        && (symbol_flags & SymbolFlags::ACCESSOR)
                            != (includes & SymbolFlags::ACCESSOR)
                    {
                        self.sym_mut(symbol).flags |= SymbolFlags::ACCESSOR;
                    }
                    symbol = self.new_symbol(SymbolFlags::NONE, name);
                }
            }
        }
        self.add_declaration_to_symbol(symbol, node, includes);
        let existing_parent = self.sym(symbol).parent;
        if existing_parent.is_nil() {
            self.sym_mut(symbol).parent = parent;
        } else if existing_parent != parent {
            self.ast
                .fail("declareSymbol: Existing symbol parent should match new one");
        }
        symbol
    }

    /// The units of the diagnostics that `report_conflicting_declarations`
    /// makes for `node` against the table symbol `symbol` (`work::DIAGNOSTIC`
    /// each, related information included): one for each earlier declaration
    /// and one for `node`; for multiple default exports, two related entries
    /// more for each earlier declaration; and the `Did you mean` entry, counted
    /// always. Each holds its declaration's name and computes its range over
    /// the name's text and leading trivia (`work::BYTE` a byte of each name's
    /// span).
    fn conflict_diagnostic_units(
        &self,
        node: Node,
        symbol: SymbolId,
        is_default_export: bool,
    ) -> u64 {
        let ast = self.ast;
        let span = |declaration: Node| {
            let name = get_name_of_declaration(ast, declaration);
            let target = if name.is_nil() { declaration } else { name };
            usize::try_from(target.end(ast).saturating_sub(target.pos(ast))).unwrap_or(0)
        };
        let declarations = &self.sym(symbol).declarations;
        // The test of `report_conflicting_declarations` for multiple default
        // exports, which makes three diagnostics for each earlier declaration:
        // its own and its "first export default" entry on it, and an "another
        // export default" entry on `node`.
        let multiple_default_exports = !declarations.is_empty()
            && (is_default_export
                || is_export_assignment(ast, node) && !node.is_export_equals(ast));
        let earlier = declarations.len();
        let (per_earlier, node_per_earlier) = if multiple_default_exports {
            (3, 1)
        } else {
            (1, 0)
        };
        let objects = earlier.saturating_mul(per_earlier).saturating_add(2);
        // Each object scans and holds the span of the declaration it is on:
        // `node`'s for its diagnostic, its `Did you mean` entry and its entries
        // per earlier declaration; each earlier one's for its own objects.
        let node_objects = earlier.saturating_mul(node_per_earlier).saturating_add(2);
        let earlier_objects = per_earlier.saturating_sub(node_per_earlier);
        let bytes = declarations.iter().fold(
            span(node).saturating_mul(node_objects),
            |total, &declaration| {
                total.saturating_add(span(declaration).saturating_mul(earlier_objects))
            },
        );
        work::units(objects, work::DIAGNOSTIC).saturating_add(work::units(bytes, work::BYTE))
    }

    /// The duplicate declaration diagnostics of Go `declareSymbolEx`'s
    /// conflict branch for `node` (declared with `includes`), whose name the
    /// table symbol `symbol` (flags `symbol_flags`) holds with flags it
    /// excludes: one on each earlier declaration and one on `node`, in Go's
    /// order.
    fn report_conflicting_declarations(
        &mut self,
        node: Node,
        data: LoadedData,
        symbol: SymbolId,
        symbol_flags: SymbolFlags,
        includes: SymbolFlags,
        is_default_export: bool,
    ) {
        // Report errors every position with duplicate declaration
        // Report errors on previous encountered declarations
        let mut message: &'static crate::diagnostics::Message =
            if symbol_flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE) {
                diag::Cannot_redeclare_block_scoped_variable_0
            } else {
                diag::Duplicate_identifier_0
            };
        let mut message_needs_name = true;
        if symbol_flags.intersects(SymbolFlags::ENUM) || includes.intersects(SymbolFlags::ENUM) {
            message =
                diag::Enum_declarations_can_only_merge_with_namespace_or_other_enum_declarations;
            message_needs_name = false;
        }
        let mut multiple_default_exports = false;
        let declarations = self.sym(symbol).declarations.clone();
        if !declarations.is_empty() {
            // If the current node is a default export of some sort, then check if
            // there are any other default exports that we need to error on.
            // We'll know whether we have other default exports depending on if `symbol` already has a declaration list set.
            if is_default_export {
                message = diag::A_module_cannot_have_multiple_default_exports;
                message_needs_name = false;
                multiple_default_exports = true;
            } else {
                // This is to properly report an error in the case "export default { }" is after export default of class declaration or function declaration.
                // Error on multiple export default in the following case:
                // 1. multiple export default of class declaration or function declaration by checking NodeFlags.Default
                // 2. multiple export default of export assignment. This one doesn't have NodeFlags.Default on (as export default doesn't considered as modifiers)
                if !declarations.is_empty()
                    && is_export_assignment(self.ast, node)
                    && !node.is_export_equals(self.ast)
                {
                    message = diag::A_module_cannot_have_multiple_default_exports;
                    message_needs_name = false;
                    multiple_default_exports = true;
                }
            }
        }
        let mut declaration_name = get_name_of_declaration_in(self.ast, node, data);
        if declaration_name.is_nil() {
            declaration_name = node;
        }
        let mut diagnostic = if message_needs_name {
            let display_name = self.get_display_name(node);
            self.create_diagnostic_for_node(declaration_name, message, args![display_name])
        } else {
            self.create_diagnostic_for_node(declaration_name, message, vec![])
        };
        if is_type_alias_declaration(self.ast, node)
            && node_is_missing(self.ast, node.type_(self.ast))
            && has_syntactic_modifier(self.ast, node, ModifierFlags::EXPORT)
            && symbol_flags
                .intersects(SymbolFlags::ALIAS | SymbolFlags::TYPE | SymbolFlags::NAMESPACE)
        {
            // export type T; - may have meant export type { T }?
            let related = self.create_diagnostic_for_node(
                node,
                diag::Did_you_mean_0,
                args![format!(
                    "export type {{ {} }}",
                    node.name(self.ast).text(self.ast)
                )],
            );
            diagnostic.related_information.push(related);
        }
        for (index, &declaration) in declarations.iter().enumerate() {
            let mut decl = get_name_of_declaration(self.ast, declaration);
            if decl.is_nil() {
                decl = declaration;
            }
            let mut d = if message_needs_name {
                let display_name = self.get_display_name(declaration);
                self.create_diagnostic_for_node(decl, message, args![display_name])
            } else {
                self.create_diagnostic_for_node(decl, message, vec![])
            };
            if multiple_default_exports {
                let related = self.create_diagnostic_for_node(
                    declaration_name,
                    if index == 0 {
                        diag::Another_export_default_is_here
                    } else {
                        diag::X_and_here
                    },
                    vec![],
                );
                d.related_information.push(related);
            }
            self.add_diagnostic(d);
            if multiple_default_exports {
                let related = self.create_diagnostic_for_node(
                    decl,
                    diag::The_first_export_default_is_here,
                    vec![],
                );
                diagnostic.related_information.push(related);
            }
        }
        self.add_diagnostic(diagnostic);
    }

    // Should not be called on a declaration with a computed property name,
    // unless it is a well known Symbol.
    // Go: binder/binder.go:301 getDeclarationName
    // PORT: returns the interned name, so a declaration interns its text once
    // and allocates nothing for an identifier name.
    pub fn get_declaration_name(&mut self, node: Node) -> Name {
        self.get_declaration_name_in(node, parsed_node_data(self.ast, node))
    }

    /// `get_declaration_name` on `d`, the data of `node` that the caller
    /// already loaded with `parsed_node_data` (query Q7-3). It holds the body.
    pub fn get_declaration_name_in(&mut self, node: Node, d: LoadedData) -> Name {
        self.get_declaration_name_of_kind(node, node.kind(self.ast), d)
    }

    /// `get_declaration_name_in` for a caller that already read `node.kind()`
    /// (`kind`).
    // PERF: parsefast1 item 2. The node kind and the name kind are each read
    // once, as Go reads its `Kind` fields (a port kind read goes through
    // the node store).
    pub fn get_declaration_name_of_kind(
        &mut self,
        node: Node,
        kind: SyntaxKind,
        d: LoadedData,
    ) -> Name {
        if kind == SyntaxKind::ExportAssignment {
            return if node.is_export_equals(self.ast) {
                Name::EXPORT_EQUALS
            } else {
                Name::DEFAULT
            };
        }
        let name = get_name_of_declaration_in(self.ast, node, d);
        if name.is_some() {
            let name_kind = name.kind(self.ast);
            // Go `ast.IsAmbientModule(node)` (binder.go:306), inline: the
            // name of a module declaration is `name`. Its kinds at pin
            // fed0bf24149f:
            // Go: ast/utilities.go:1707 IsAmbientModule
            if kind == SyntaxKind::ModuleDeclaration
                && (name_kind == SyntaxKind::StringLiteral
                    || is_global_scope_augmentation(self.ast, node))
            {
                let module_name = name.text(self.ast);
                if is_global_scope_augmentation(self.ast, node) {
                    return Name::INTERNAL_GLOBAL;
                }
                if let Pattern::Star { .. } = try_parse_pattern(module_name) {
                    let attributes = node.attributes(self.ast);
                    if attributes.is_some() {
                        return self.ast.names.intern(&format!(
                            "{INTERNAL_SYMBOL_NAME_PREFIX}\"{module_name}\"pattern@{}",
                            get_node_id(self.ast, attributes)
                        ));
                    }
                }
                return self.ast.names.intern(&format!("\"{module_name}\""));
            }
            if name_kind == SyntaxKind::PrivateIdentifier {
                // containingClass exists because private names only allowed inside classes
                // A private name of a class member walks one step; one of an
                // object or type literal walks up to the nearest class, past
                // the levels the binary frames bind as one.
                let ast = self.ast;
                let containing_class =
                    work::counted(ast, |steps| get_containing_class_counted(ast, node, steps));
                if containing_class.is_nil() {
                    // we can get here in cases where there is already a parse error.
                    return Name::INTERNAL_MISSING;
                }
                let private_name = self
                    .ast
                    .names
                    .intern(&get_symbol_name_for_private_identifier(
                        self.ast,
                        containing_class,
                        name.text(self.ast),
                    ));
                // PORT: Go gives the class symbol its id here
                // (`ast.GetSymbolId`); `program::bind_all` gives it after
                // the bind, in Go's bind order.
                // The classes in their first-seen order, with a set for the
                // test (the port's scan of the list was quadratic in the
                // classes of a file).
                if self.private_name_class_set.insert(containing_class) {
                    self.file_bind.private_name_classes.push(containing_class);
                }
                return private_name;
            }
            // Go `ast.IsPropertyNameLiteral(name) || ast.IsJsxNamespacedName(name)`
            // (binder.go:327), inline; the JSX kind is deleted (R-11). The
            // kinds at pin fed0bf24149f:
            // Go: ast/utilities.go:309 IsPropertyNameLiteral
            if matches!(
                name_kind,
                SyntaxKind::Identifier
                    | SyntaxKind::StringLiteral
                    | SyntaxKind::NoSubstitutionTemplateLiteral
                    | SyntaxKind::NumericLiteral
            ) {
                // PERF: U1 (a). An identifier name reads the name interned at
                // parse (`Node::text_name`), with no text load and no intern.
                if name_kind == SyntaxKind::Identifier {
                    return name.text_name(self.ast);
                }
                return self.ast.names.intern(name.text(self.ast));
            }
            if name_kind == SyntaxKind::ComputedPropertyName {
                let name_expression = name.expression(self.ast);
                // treat computed property names where expression is string/numeric literal as just string/numeric literal
                if is_string_or_numeric_literal_like(self.ast, name_expression) {
                    return self.ast.names.intern(name_expression.text(self.ast));
                }
                if is_signed_numeric_literal(self.ast, name_expression) {
                    return self.ast.names.intern(&format!(
                        "{}{}",
                        token_to_string(name_expression.operator(self.ast)),
                        name_expression.operand(self.ast).text(self.ast)
                    ));
                }
                self.ast.fail(
                    "getDeclarationName: Only computed properties with literal names have declaration names",
                );
                return Name::INTERNAL_MISSING;
            }
            return Name::INTERNAL_MISSING;
        }
        match kind {
            SyntaxKind::Constructor => return Name::INTERNAL_CONSTRUCTOR,
            SyntaxKind::FunctionType | SyntaxKind::CallSignature => {
                return Name::INTERNAL_CALL;
            }
            SyntaxKind::ConstructorType | SyntaxKind::ConstructSignature => {
                return Name::INTERNAL_NEW;
            }
            SyntaxKind::IndexSignature => return Name::INTERNAL_INDEX,
            SyntaxKind::ExportDeclaration => return Name::INTERNAL_EXPORT_STAR,
            SyntaxKind::SourceFile | SyntaxKind::BinaryExpression => {
                return Name::EXPORT_EQUALS;
            }
            _ => {}
        }
        Name::INTERNAL_MISSING
    }

    // Go: binder/binder.go:362 getDisplayName
    pub fn get_display_name(&mut self, node: Node) -> String {
        let name_node = node.name(self.ast);
        if name_node.is_some() {
            return declaration_name_to_string(self.ast, name_node);
        }
        let name = self.get_declaration_name(node);
        if name != Name::INTERNAL_MISSING {
            return self.ast.names.text(&name).to_string();
        }
        "(Missing)".to_string()
    }
}

// Go: binder/binder.go:374 GetSymbolNameForPrivateIdentifier
//
// PORT: Go puts `ast.GetSymbolId(containingClassSymbol)`, a lazy global id,
// in the name. Here the number is the key of the class node
// (`private_name_key`), so the binder and the checker give the class the
// same names, and `symbol_name_with_class_id` puts the Go id back where Go shows
// `symbol.Name`: the API and the node builder
// (`create_access_from_symbol_chain`). The binder notes the class
// (`FileBindData::private_name_classes`), and `program::bind_all` gives it
// its id after the bind, as Go's bind does. The binder passes the
// containing class node; the checker passes the class symbol
// (`get_symbol_name_for_private_identifier_of_symbol`).
// PORT: edleak1. The number was the arena index of the class symbol, so
// each bind of an edited file (a new class symbol) interned new names.
#[must_use]
pub fn get_symbol_name_for_private_identifier(
    ast: &Ast,
    containing_class: Node,
    description: &str,
) -> String {
    format!(
        "{}#{}@{}",
        INTERNAL_SYMBOL_NAME_PREFIX,
        private_name_key(ast, containing_class),
        description
    )
}

/// Rust-only (edleak1): the number in the private names of class-like node
/// `class` (`get_symbol_name_for_private_identifier`). It is unique among
/// the classes of a program: the hash of the file name in the high bits,
/// and the store handle of the class name (of the class node when it has
/// none) in the low 32 bits. The next version of an edited file gives the
/// same class the same key when the edit adds or removes no node before its
/// name (a node gets its handle when the parser makes it, and a class node
/// after its members), so its names are interned again only then. The key
/// is at least 2^32, above every symbol id
/// (`get_symbol_name_for_private_identifier_of_symbol`).
// PORT: a hash of the file name, not an id, so the key needs no shared
// table: two file names with one 64-bit hash and one handle would share
// names.
#[must_use]
pub fn private_name_key(ast: &Ast, class: Node) -> u128 {
    let name = class.name(ast);
    let identity = if name.is_some() { name } else { class };
    let file = source_file_file_name(ast, get_source_file_of_node(ast, class));
    let file_hash = xxhash_rust::xxh3::xxh3_64(file.as_bytes());
    // (hash + 1) << 32 | the low half of the handle: no bit leaves the u128.
    let high = u128::from(file_hash)
        .saturating_add(1)
        .checked_shl(32)
        .unwrap_or(0);
    high | u128::from(identity.0 & 0xffff_ffff)
}

/// Go `GetSymbolNameForPrivateIdentifier(containingClassSymbol, description)`
/// for the checker, which has the symbol. A symbol that a class-like node
/// declares (`node.symbol()`, the binder symbol) gets the names that the
/// binder gave its members. Any other symbol (an interface, a merged copy
/// of a class) gets its id as the number: Go's id of such a symbol differs
/// from the class's too, so no member of the class matches, and an id is
/// below 2^32, so it matches no class key.
#[must_use]
pub fn get_symbol_name_for_private_identifier_of_symbol(
    ast: &Ast,
    symbols: &SymbolArena,
    containing_class_symbol: SymbolId,
    description: &str,
) -> String {
    let class = symbols
        .sym(containing_class_symbol)
        .declarations
        .iter()
        .copied()
        .find(|&declaration| {
            is_class_like(ast, declaration) && declaration.symbol(ast) == containing_class_symbol
        });
    match class {
        Some(class) => get_symbol_name_for_private_identifier(ast, class, description),
        None => format!(
            "{}#{}@{}",
            INTERNAL_SYMBOL_NAME_PREFIX, containing_class_symbol.0, description
        ),
    }
}

/// Rust-only: the text of Go `symbol.Name` for `symbol`, as the API returns
/// it (Go api/session.go:75 `newSymbolResponse`). A private identifier name
/// holds the key of its class (`get_symbol_name_for_private_identifier`).
/// Go holds `ast.GetSymbolId` of the class there, which is also the API
/// handle of the class (Go api/proto.go:40 `SymbolHandle`). This returns the
/// name with that id (`get_symbol_id`). Other names come back as they are.
/// Only a symbol that a private identifier declares, in a class whose key
/// the name holds, has such a name; a name that source text spells stays.
#[must_use]
pub fn symbol_name_with_class_id(ast: &Ast, symbols: &SymbolArena, symbol: SymbolId) -> String {
    private_name_with_class_id(ast, symbols, symbol)
        .unwrap_or_else(|| ast.names.text(&symbols.sym(symbol).name).to_string())
}

/// `symbol_name_with_class_id` for a private identifier name only: None when the name
/// of `symbol` holds no class key, so the caller keeps the name it has.
#[must_use]
pub fn private_name_with_class_id(
    ast: &Ast,
    symbols: &SymbolArena,
    symbol: SymbolId,
) -> Option<String> {
    let s = symbols.sym(symbol);
    if !s.name.is_internal() {
        return None;
    }
    let rest = ast
        .names
        .text(&s.name)
        .strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX)?
        .strip_prefix('#')?;
    let at = rest.find('@')?;
    let (key, description) = rest.split_at_checked(at)?;
    let key = key.parse::<u128>().ok()?;
    // The binder names a private identifier declaration after its
    // containing class (`get_declaration_name_of_kind`).
    let class = s
        .declarations
        .iter()
        .filter(|&&declaration| {
            is_private_identifier(ast, get_name_of_declaration(ast, declaration))
        })
        .map(|&declaration| get_containing_class(ast, declaration))
        .find(|&class| class.is_some() && private_name_key(ast, class) == key)?;
    Some(format!(
        "{}#{}{}",
        INTERNAL_SYMBOL_NAME_PREFIX,
        get_symbol_id(symbols, class.symbol(ast)),
        description
    ))
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:378 declareModuleMember
    pub fn declare_module_member(
        &mut self,
        node: Node,
        symbol_flags: SymbolFlags,
        symbol_excludes: SymbolFlags,
    ) -> SymbolId {
        let container = self.container;
        let has_export_modifier = work::counted(self.ast, |steps| {
            get_combined_modifier_flags_counted(self.ast, node, steps)
        })
        .intersects(ModifierFlags::EXPORT);
        if symbol_flags.intersects(SymbolFlags::ALIAS) {
            if node.kind(self.ast) == SyntaxKind::ExportSpecifier
                || (node.kind(self.ast) == SyntaxKind::ImportEqualsDeclaration
                    && has_export_modifier)
            {
                let container_symbol = self.node_symbol(container);
                let exports = self.get_container_exports(container, container_symbol);
                return self.declare_symbol(
                    exports,
                    container_symbol,
                    node,
                    symbol_flags,
                    symbol_excludes,
                );
            }
            let locals = self.get_locals(container);
            return self.declare_symbol(
                locals,
                SymbolId::NIL, /*parent*/
                node,
                symbol_flags,
                symbol_excludes,
            );
        }
        // Exported module members are given 2 symbols: A local symbol that is classified with an ExportValue flag,
        // and an associated export symbol with all the correct flags set on it. There are 2 main reasons:
        //
        //   1. We treat locals and exports of the same name as mutually exclusive within a container.
        //      That means the binder will issue a Duplicate Identifier error if you mix locals and exports
        //      with the same name in the same container.
        //      TODO: Make this a more specific error and decouple it from the exclusion logic.
        //   2. When we checkIdentifier in the checker, we set its resolved symbol to the local symbol,
        //      but return the export symbol (by calling getExportSymbolOfValueSymbolIfExported). That way
        //      when the emitter comes back to it, it knows not to qualify the name if it was found in a containing scope.
        //
        // NOTE: Nested ambient modules always should go to to 'locals' table to prevent their automatic merge
        //       during global merging in the checker. Why? The only case when ambient module is permitted inside another module is module augmentation
        //       and this case is specially handled. Module augmentations should only be merged with original module definition
        //       and should never be merged directly with other augmentation, and the latter case would be possible if automatic merge is allowed.
        if !is_ambient_module(self.ast, node)
            && (has_export_modifier
                || self
                    .node_flags(container)
                    .intersects(NodeFlags::EXPORT_CONTEXT))
        {
            if !is_locals_container(self.ast, container)
                || (has_syntactic_modifier(self.ast, node, ModifierFlags::DEFAULT)
                    && self.get_declaration_name(node) == Name::INTERNAL_MISSING)
            {
                let container_symbol = self.node_symbol(container);
                let exports = self.get_container_exports(container, container_symbol);
                return self.declare_symbol(
                    exports,
                    container_symbol,
                    node,
                    symbol_flags,
                    symbol_excludes,
                );
                // No local symbol for an unnamed default!
            }
            let export_kind = if symbol_flags.intersects(SymbolFlags::VALUE) {
                SymbolFlags::EXPORT_VALUE
            } else {
                SymbolFlags::NONE
            };
            let locals = self.get_locals(container);
            let local = self.declare_symbol(
                locals,
                SymbolId::NIL, /*parent*/
                node,
                export_kind,
                symbol_excludes,
            );
            let container_symbol = self.node_symbol(container);
            let exports = self.get_container_exports(container, container_symbol);
            let export_symbol = self.declare_symbol(
                exports,
                container_symbol,
                node,
                symbol_flags,
                symbol_excludes,
            );
            self.sym_mut(local).export_symbol = export_symbol;
            self.set_node_local_symbol(node, local);
            return local;
        }
        let locals = self.get_locals(container);
        self.declare_symbol(
            locals,
            SymbolId::NIL, /*parent*/
            node,
            symbol_flags,
            symbol_excludes,
        )
    }

    // Go: binder/binder.go:419 declareClassMember
    pub fn declare_class_member(
        &mut self,
        node: Node,
        symbol_flags: SymbolFlags,
        symbol_excludes: SymbolFlags,
    ) -> SymbolId {
        let container_symbol = self.node_symbol(self.container);
        if is_static(self.ast, node) {
            let exports = get_exports(&mut self.symbols, container_symbol);
            return self.declare_symbol(
                exports,
                container_symbol,
                node,
                symbol_flags,
                symbol_excludes,
            );
        }
        let members = self.get_container_members(self.container, container_symbol);
        self.declare_symbol(
            members,
            container_symbol,
            node,
            symbol_flags,
            symbol_excludes,
        )
    }

    // Go: binder/binder.go:426 declareSourceFileMember
    pub fn declare_source_file_member(
        &mut self,
        node: Node,
        symbol_flags: SymbolFlags,
        symbol_excludes: SymbolFlags,
    ) -> SymbolId {
        if is_external_module(self.ast, self.file) {
            return self.declare_module_member(node, symbol_flags, symbol_excludes);
        }
        let locals = self.get_locals(self.file);
        self.declare_symbol(
            locals,
            SymbolId::NIL, /*parent*/
            node,
            symbol_flags,
            symbol_excludes,
        )
    }

    // Go: binder/binder.go:433 declareSymbolAndAddToSymbolTable
    pub fn declare_symbol_and_add_to_symbol_table(
        &mut self,
        node: Node,
        symbol_flags: SymbolFlags,
        symbol_excludes: SymbolFlags,
    ) -> SymbolId {
        match self.container.kind(self.ast) {
            SyntaxKind::ModuleDeclaration => {
                return self.declare_module_member(node, symbol_flags, symbol_excludes);
            }
            SyntaxKind::SourceFile => {
                return self.declare_source_file_member(node, symbol_flags, symbol_excludes);
            }
            SyntaxKind::ClassExpression | SyntaxKind::ClassDeclaration => {
                return self.declare_class_member(node, symbol_flags, symbol_excludes);
            }
            SyntaxKind::EnumDeclaration => {
                let container_symbol = self.node_symbol(self.container);
                let exports = self.get_container_exports(self.container, container_symbol);
                return self.declare_symbol(
                    exports,
                    container_symbol,
                    node,
                    symbol_flags,
                    symbol_excludes,
                );
            }
            SyntaxKind::TypeLiteral
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::InterfaceDeclaration => {
                let container_symbol = self.node_symbol(self.container);
                let members = self.get_container_members(self.container, container_symbol);
                return self.declare_symbol(
                    members,
                    container_symbol,
                    node,
                    symbol_flags,
                    symbol_excludes,
                );
            }
            SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::IndexSignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::MappedType => {
                let locals = self.get_locals(self.container);
                return self.declare_symbol(
                    locals,
                    SymbolId::NIL, /*parent*/
                    node,
                    symbol_flags,
                    symbol_excludes,
                );
            }
            _ => {}
        }
        self.ast
            .fail("Unhandled case in declareSymbolAndAddToSymbolTable");
        SymbolId::NIL
    }

    // Go: binder/binder.go:776 bindModuleDeclaration
    pub fn bind_module_declaration(&mut self, node: Node) {
        self.set_export_context_flag(node);
        if is_ambient_module(self.ast, node) {
            if has_syntactic_modifier(self.ast, node, ModifierFlags::EXPORT) {
                self.error_on_first_token(
                    node,
                    diag::X_export_modifier_cannot_be_applied_to_ambient_modules_and_module_augmentations_since_they_are_always_visible,
                    vec![],
                );
            }
            if is_module_augmentation_external(self.ast, node) {
                self.declare_module_symbol(node);
            } else {
                let name = node.name(self.ast);
                let symbol = self.declare_symbol_and_add_to_symbol_table(
                    node,
                    SymbolFlags::VALUE_MODULE,
                    SymbolFlags::VALUE_MODULE_EXCLUDES,
                );

                if is_string_literal(self.ast, name) {
                    let attributes = node.attributes(self.ast);
                    match try_parse_pattern(name.text(self.ast)) {
                        Pattern::Invalid => {
                            // An invalid pattern - must have multiple wildcards.
                            self.error_on_first_token(
                                name,
                                diag::Pattern_0_can_have_at_most_one_Asterisk_character,
                                args![name.text(self.ast)],
                            );
                        }
                        Pattern::Star { prefix, suffix } => {
                            self.file_bind
                                .pattern_ambient_modules
                                .push(PatternAmbientModule {
                                    pattern_prefix: prefix.to_string(),
                                    pattern_suffix: suffix.to_string(),
                                    symbol,
                                });
                        }
                        Pattern::Exact => {
                            if attributes.is_some() {
                                self.error_on_node(
                                    name,
                                    diag::An_ambient_module_declaration_with_import_attributes_must_use_a_pattern_name_with_an_Asterisk_character,
                                    args![],
                                );
                            }
                        }
                    }
                }
            }
        } else {
            let state = self.declare_module_symbol(node);
            if state != ModuleInstanceState::NON_INSTANTIATED {
                let symbol = self.node_symbol(node);
                let symbol_flags = self.sym(symbol).flags;
                // if module was already merged with some function, class or non-const enum, treat it as non-const-enum-only
                let const_enum_only_module = !symbol_flags
                    .intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS | SymbolFlags::REGULAR_ENUM)
                    // Current must be `const enum` only
                    && state == ModuleInstanceState::CONST_ENUM_ONLY
                    // Can't have been set to 'false' in a previous merged symbol. ('undefined' OK)
                    && !self.not_const_enum_only_modules.contains(&symbol);
                if const_enum_only_module {
                    self.sym_mut(symbol).flags |= SymbolFlags::CONST_ENUM_ONLY_MODULE;
                } else {
                    let flags = self.sym(symbol).flags;
                    self.sym_mut(symbol).flags = flags.without(SymbolFlags::CONST_ENUM_ONLY_MODULE);
                    self.not_const_enum_only_modules.insert(symbol);
                }
            }
        }
    }

    // Go: binder/binder.go:821 declareModuleSymbol
    pub fn declare_module_symbol(&mut self, node: Node) -> ModuleInstanceState {
        let ast = self.ast;
        let state = work::counted_at(ast, work::VISIT, |steps| {
            get_module_instance_state_counted(ast, node, steps, work::steps_left(ast, work::VISIT))
        });
        let instantiated = state != ModuleInstanceState::NON_INSTANTIATED;
        self.declare_symbol_and_add_to_symbol_table(
            node,
            if instantiated {
                SymbolFlags::VALUE_MODULE
            } else {
                SymbolFlags::NAMESPACE_MODULE
            },
            if instantiated {
                SymbolFlags::VALUE_MODULE_EXCLUDES
            } else {
                SymbolFlags::NAMESPACE_MODULE_EXCLUDES
            },
        );
        state
    }
}

// Go: core/pattern.go:5 Pattern
//
// PORT: private copy of `core.Pattern` / `core.TryParsePattern` for
// `bindModuleDeclaration`; the contract names no crate module for Go `core`
// helpers. `PatternAmbientModule` stores the prefix and suffix instead.
// Go's `Text` and `StarIndex` (-1 for an exact match) become the variants:
// `IsValid` (core/pattern.go:18) is false only for `Invalid`, the zero
// `Pattern` that `TryParsePattern` gives for more than one `*`, and a valid
// pattern's star is inside its text, so the text splits around it.
enum Pattern<'t> {
    /// No `*` (Go `StarIndex` -1).
    Exact,
    /// One `*`, with the text before and after it.
    Star { prefix: &'t str, suffix: &'t str },
    /// More than one `*` (Go's zero `Pattern`, which `IsValid` rejects).
    Invalid,
}

// Go: core/pattern.go:10 TryParsePattern
fn try_parse_pattern(pattern: &str) -> Pattern<'_> {
    match pattern.split_once('*') {
        None => Pattern::Exact,
        Some((prefix, suffix)) if !suffix.contains('*') => Pattern::Star { prefix, suffix },
        Some(_) => Pattern::Invalid,
    }
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:2535 addToContainerChain
    pub fn add_to_container_chain(&mut self, next: Node) {
        if self.last_container.is_some() {
            let last_container = self.last_container;
            self.set_next_container(last_container, next);
        }
        self.last_container = next;
    }

    // Go: binder/binder.go:2542 addDeclarationToSymbol
    // PERF: one `&mut Symbol` for the whole function, as Go writes the fields
    // of one struct (5 to 7 arena lookups before). The single declaration is
    // pushed in place: built in a local and stored, the 16-byte list went
    // through the stack with two 8-byte stores and one 16-byte load (a store
    // forwarding stall on every new symbol).
    pub fn add_declaration_to_symbol(
        &mut self,
        symbol: SymbolId,
        node: Node,
        symbol_flags: SymbolFlags,
    ) {
        self.set_node_symbol(node, symbol);
        let ast = self.ast;
        let s = self.symbols.sym_mut(symbol);
        s.flags |= symbol_flags;
        // PORT: Go `newSingleDeclaration` for a nil list, else
        // `core.AppendIfUnique`. A push on the empty list makes the same
        // single declaration (`new_single_declaration`). The scan of the
        // declarations is charged (`work`): a name declared n times costs n².
        work::charge(ast, work::units(s.declarations.len(), work::COMPARE));
        if !s.declarations.contains(&node) {
            s.declarations.push(node);
        }
        // On merge of const enum module with class or function, reset const enum only flag (namespaces will already recalculate)
        if s.flags.intersects(SymbolFlags::CONST_ENUM_ONLY_MODULE)
            && s.flags
                .intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS | SymbolFlags::REGULAR_ENUM)
        {
            s.flags = s.flags.without(SymbolFlags::CONST_ENUM_ONLY_MODULE);
            self.not_const_enum_only_modules.insert(symbol);
        }
        // Go `SetValueDeclaration(symbol, node)`.
        if symbol_flags.intersects(SymbolFlags::VALUE)
            && takes_value_declaration(self.ast, s.value_declaration, node)
        {
            s.value_declaration = node;
        }
    }
    /// Go `newSymbol(flags, name)`, then `addDeclarationToSymbol(symbol,
    /// node, includes)` and `symbol.Parent = parent`: `declare_symbol`
    /// for a name that its table does not hold yet. The caller writes the
    /// table.
    // PERF: parsefast1 item 2. The symbol is pushed with all its fields, as
    // Go writes the fields of one struct, and not made empty and then
    // written field by field through the arena.
    pub(crate) fn new_declared_symbol(
        &mut self,
        name: Name,
        flags: SymbolFlags,
        node: Node,
        includes: SymbolFlags,
        parent: SymbolId,
    ) -> SymbolId {
        self.symbol_count = self.symbol_count.saturating_add(1);
        let mut flags = flags | includes;
        // On merge of const enum module with class or function, reset const enum only flag (namespaces will already recalculate)
        let const_enum_reset = flags.intersects(SymbolFlags::CONST_ENUM_ONLY_MODULE)
            && flags
                .intersects(SymbolFlags::FUNCTION | SymbolFlags::CLASS | SymbolFlags::REGULAR_ENUM);
        if const_enum_reset {
            flags = flags.without(SymbolFlags::CONST_ENUM_ONLY_MODULE);
        }
        let declarations = self.new_single_declaration(node);
        // Go `SetValueDeclaration` on a symbol with no value declaration.
        let value_declaration = if includes.intersects(SymbolFlags::VALUE) {
            node
        } else {
            Node::NIL
        };
        let symbol = self.symbols.push_symbol(Symbol {
            flags,
            name,
            declarations,
            value_declaration,
            parent,
            ..Symbol::default()
        });
        if const_enum_reset {
            self.not_const_enum_only_modules.insert(symbol);
        }
        self.set_node_symbol(node, symbol);
        symbol
    }
}

// Go: binder/binder.go:2560 SetValueDeclaration
pub fn set_value_declaration(ast: &Ast, symbols: &mut SymbolArena, symbol: SymbolId, node: Node) {
    if takes_value_declaration(ast, symbols.sym(symbol).value_declaration, node) {
        symbols.sym_mut(symbol).value_declaration = node;
    }
}

/// The test of Go `SetValueDeclaration`: whether `node` replaces the value
/// declaration `value_declaration` of its symbol.
// Go: binder/binder.go:2560 SetValueDeclaration
// PERF: reads each node kind once (Go reads `Kind` fields; a port kind read
// goes through the node store).
#[inline]
fn takes_value_declaration(ast: &Ast, value_declaration: Node, node: Node) -> bool {
    if value_declaration.is_nil() {
        return true;
    }
    let value_kind = value_declaration.kind(ast);
    let node_kind = node.kind(ast);
    // Non-assignment declarations take precedence over assignment declarations and
    // non-namespace declarations take precedence over namespace declarations.
    is_assignment_declaration_kind(value_kind) && !is_assignment_declaration_kind(node_kind)
        || value_kind != node_kind && is_effective_module_declaration_kind(value_kind)
}

// Go: binder/binder.go:2756 getOptionalSymbolFlagForNode
// PERF: query Q7-3. `d` is the data of `node`, which the caller already
// loaded with `parsed_node_data`.
// Out of line: `bind` is on the recursion of every nested node, so what is
// inlined into it lowers the deepest input that fits the stack (ARC-006).
#[inline(never)]
pub fn get_optional_symbol_flag_for_node(ast: &Ast, node: Node, d: LoadedData) -> SymbolFlags {
    let postfix_token = node.postfix_token_in(ast, d);
    if postfix_token.is_some() && postfix_token.kind(ast) == SyntaxKind::QuestionToken {
        SymbolFlags::OPTIONAL
    } else {
        SymbolFlags::NONE
    }
}

// Go: binder/binder.go:2761 isFunctionSymbol
pub fn is_function_symbol(ast: &Ast, symbols: &SymbolArena, symbol: SymbolId) -> bool {
    let d = symbols.sym(symbol).value_declaration;
    if d.is_some() {
        if is_function_declaration(ast, d) {
            return true;
        }
        if is_variable_declaration(ast, d) {
            let initializer = d.initializer(ast);
            if initializer.is_some() {
                return is_function_like(ast, initializer);
            }
        }
    }
    false
}

// Go: binder/binder.go:2777 isStatementCondition
pub fn is_statement_condition(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
            parent.expression(ast) == node
        }
        SyntaxKind::ForStatement => parent.condition(ast) == node,
        SyntaxKind::ConditionalExpression => parent.condition(ast) == node,
        _ => false,
    }
}

// Go: binder/binder.go:2789 isTopLevelLogicalExpression
// PERF: parsefast1 item 2. Each parent is read once (Go reads the
// `Parent` field each time).
pub fn is_top_level_logical_expression(ast: &Ast, node: Node) -> bool {
    let mut node = node;
    let mut parent = node.parent(ast);
    while is_parenthesized_expression(ast, parent)
        || is_prefix_unary_expression(ast, parent)
            && parent.operator(ast) == SyntaxKind::ExclamationToken
    {
        node = parent;
        parent = node.parent(ast);
    }
    !is_statement_condition(ast, node)
        && !is_logical_expression(ast, parent)
        && !(is_optional_chain(ast, parent) && parent.expression(ast) == node)
}

// Go: binder/binder.go:2796 isAssignmentDeclaration
pub fn is_assignment_declaration(ast: &Ast, decl: Node) -> bool {
    is_assignment_declaration_kind(decl.kind(ast))
}

/// `is_assignment_declaration` of a node of kind `kind`: binary, access,
/// identifier or call expression.
// Go: binder/binder.go:2796 isAssignmentDeclaration
// Go: ast/utilities.go:528 IsAccessExpression
#[inline]
fn is_assignment_declaration_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::BinaryExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::Identifier
            | SyntaxKind::CallExpression
    )
}

// Go: binder/binder.go:2800 isEffectiveModuleDeclaration
pub fn is_effective_module_declaration(ast: &Ast, node: Node) -> bool {
    is_effective_module_declaration_kind(node.kind(ast))
}

/// `is_effective_module_declaration` of a node of kind `kind`.
// Go: binder/binder.go:2800 isEffectiveModuleDeclaration
#[inline]
fn is_effective_module_declaration_kind(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::ModuleDeclaration | SyntaxKind::Identifier)
}
