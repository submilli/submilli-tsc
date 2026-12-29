//! How each construct is written (DIA-005): the note of a syntax error
//! whose message names a token alone (`')' expected.`), by the construct
//! the parser was reading.

use crate::prelude::SyntaxKind;

/// How the construct `kind` is written, for an error at the token
/// `expected` (empty where the message names none); `None` of a construct
/// that does not take the token, whose error is of one around it.
pub(super) fn form(kind: SyntaxKind, expected: &str) -> Option<&'static str> {
    if expected == ";" {
        return ended(kind);
    }
    statement(kind)
        .or_else(|| declaration(kind))
        .or_else(|| type_or_value(kind, expected))
}

/// The statements and members that a `;` ends.
fn ended(kind: SyntaxKind) -> Option<&'static str> {
    Some(match kind {
        SyntaxKind::VariableStatement | SyntaxKind::VariableDeclaration => {
            "a declaration ends with `;`: `const name: T = value;`"
        }
        SyntaxKind::ForStatement => {
            "the head of a `for` has two `;`: `for (let i = 0; i < n; i++) { … }`"
        }
        SyntaxKind::ReturnStatement => "a `return` ends with `;`: `return value;`",
        SyntaxKind::ThrowStatement => "a `throw` ends with `;`: `throw new Error(\"message\");`",
        SyntaxKind::BreakStatement => "a `break` ends with `;`: `break;`",
        SyntaxKind::ContinueStatement => "a `continue` ends with `;`: `continue;`",
        SyntaxKind::ImportDeclaration => {
            "an import ends with `;`: `import { name } from \"package\";`"
        }
        SyntaxKind::ExportDeclaration => {
            "an export ends with `;`: `export { name } from \"./module\";`"
        }
        SyntaxKind::TypeAliasDeclaration => "a type ends with `;`: `type Name = T;`",
        SyntaxKind::PropertyDeclaration => "a field of a class ends with `;`: `name: T = value;`",
        SyntaxKind::PropertySignature | SyntaxKind::MethodSignature => {
            "a member of a type ends with `;`: `name: T;`"
        }
        SyntaxKind::ExpressionStatement => {
            "a statement ends with `;`: end the one before with it, or join the two with an operator or a `,`"
        }
        _ => return None,
    })
}

fn statement(kind: SyntaxKind) -> Option<&'static str> {
    Some(match kind {
        SyntaxKind::IfStatement => "an `if` is written `if (test) { … } else { … }`",
        SyntaxKind::DoStatement => "a `do` loop is written `do { … } while (test);`",
        SyntaxKind::WhileStatement => "a `while` loop is written `while (test) { … }`",
        SyntaxKind::ForStatement => "a `for` loop is written `for (let i = 0; i < n; i++) { … }`",
        SyntaxKind::ForInStatement => {
            "a `for…in` loop is written `for (const key in object) { … }`"
        }
        SyntaxKind::ForOfStatement => {
            "a `for…of` loop is written `for (const item of items) { … }`"
        }
        SyntaxKind::ReturnStatement => "a `return` is written `return value;`",
        SyntaxKind::ThrowStatement => "a `throw` is written `throw new Error(\"message\");`",
        SyntaxKind::BreakStatement => {
            "a `break` is written `break;`, or `break label;` with the label of a loop around it"
        }
        SyntaxKind::ContinueStatement => {
            "a `continue` is written `continue;`, or `continue label;` with the label of a loop around it"
        }
        SyntaxKind::SwitchStatement | SyntaxKind::CaseBlock => {
            "a `switch` is written `switch (value) { case 1: …; break; default: … }`"
        }
        SyntaxKind::CaseClause => "a clause of a `switch` is written `case value: …; break;`",
        SyntaxKind::DefaultClause => "the last clause of a `switch` is written `default: …`",
        SyntaxKind::TryStatement | SyntaxKind::CatchClause => {
            "a `try` is written `try { … } catch (error) { … } finally { … }`, each clause at most once and in this order"
        }
        _ => return None,
    })
}

fn declaration(kind: SyntaxKind) -> Option<&'static str> {
    Some(match kind {
        SyntaxKind::VariableStatement | SyntaxKind::VariableDeclaration => {
            "a variable is written `const name: T = value;`"
        }
        SyntaxKind::FunctionDeclaration => {
            "a function is written `function name(a: A, b: B): R { … }`"
        }
        SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => {
            "a class is written `class Name { field: T = value; method(a: A): R { … } }`"
        }
        SyntaxKind::Constructor => "a constructor is written `constructor(a: A) { … }`",
        SyntaxKind::MethodDeclaration => "a method is written `name(a: A): R { … }`",
        SyntaxKind::GetAccessor => "a getter is written `get name(): T { … }`",
        SyntaxKind::SetAccessor => "a setter is written `set name(value: T) { … }`",
        SyntaxKind::PropertyDeclaration => "a field of a class is written `name: T = value;`",
        SyntaxKind::InterfaceDeclaration => {
            "an interface is written `interface Name { field: T; method(a: A): R; }`"
        }
        SyntaxKind::TypeAliasDeclaration => "a type is written `type Name = T;`",
        SyntaxKind::EnumDeclaration => {
            "an enum is written `enum Name { First, Second }`, or with values, `First = \"first\"`"
        }
        SyntaxKind::ModuleDeclaration => "a namespace is written `namespace Name { … }`",
        SyntaxKind::ImportDeclaration
        | SyntaxKind::ImportClause
        | SyntaxKind::NamedImports
        | SyntaxKind::NamespaceImport
        | SyntaxKind::ImportSpecifier => {
            "an import is written `import { name, other as alias } from \"package\";` or `import * as name from \"package\";`"
        }
        SyntaxKind::ExportDeclaration | SyntaxKind::NamedExports | SyntaxKind::ExportSpecifier => {
            "an export is written `export { name, other as alias };`, or before the declaration: `export function name() { … }`"
        }
        SyntaxKind::Parameter => "parameters are written `(a: A, b: B)`, with `,` between two",
        SyntaxKind::TypeParameter => {
            "type parameters are written `<T, U extends Base>`, with `,` between two"
        }
        SyntaxKind::PropertySignature => {
            "a field of a type is written `name: T;`, or `name?: T;` for one that may be left out"
        }
        SyntaxKind::MethodSignature => "a method of a type is written `name(a: A): R;`",
        SyntaxKind::CallSignature => "a type that is called is written `(a: A) => R`",
        SyntaxKind::ConstructSignature => "a constructor in a type is written `new (a: A): R;`",
        SyntaxKind::IndexSignature => "an index signature is written `[key: string]: T;`",
        SyntaxKind::HeritageClause => {
            "the header of a class is written `class Name extends Base implements Shape, Other { … }`"
        }
        _ => return None,
    })
}

fn type_or_value(kind: SyntaxKind, expected: &str) -> Option<&'static str> {
    Some(match (kind, expected) {
        (SyntaxKind::Block, "}") => "a block ends with `}`: close each `{` that is open",
        (SyntaxKind::FunctionType, _) => {
            "the type of a function names its parameters: `(a: A, b: B) => R`"
        }
        (SyntaxKind::ConstructorType, _) => {
            "the type of a constructor is written `new (a: A) => R`"
        }
        (SyntaxKind::ParenthesizedType, _) => {
            "a type in parentheses ends with `)`: `(A | B)[]`; the type of a function names its parameters: `(a: A) => R`"
        }
        (SyntaxKind::ArrayType | SyntaxKind::IndexedAccessType, _) => {
            "the type of an array is written `T[]`, the type of a member `T[\"name\"]`"
        }
        (SyntaxKind::TupleType, _) => {
            "a tuple type is written `[A, B]`, with `,` between two elements"
        }
        (SyntaxKind::TypeLiteral, _) => "the type of an object is written `{ name: T; other?: U }`",
        (SyntaxKind::MappedType, _) => "a mapped type is written `{ [K in Keys]: T }`",
        (SyntaxKind::ConditionalType, _) => "a conditional type is written `T extends U ? A : B`",
        (SyntaxKind::TemplateLiteralType | SyntaxKind::TemplateLiteralTypeSpan, _) => {
            "a template type is written `` `text${T}text` ``: close each `${` with `}`"
        }
        (SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments, "," | ">") => {
            "type arguments are written `Name<A, B>`, with `,` between two"
        }
        (SyntaxKind::ArrowFunction, _) => {
            "an arrow function is written `(a: A, b: B): R => value`, or with a body `(a: A) => { … }`"
        }
        (SyntaxKind::FunctionExpression, _) => {
            "a function is written `function (a: A, b: B): R { … }`"
        }
        (SyntaxKind::ConditionalExpression, _) => "a conditional is written `test ? value : other`",
        (SyntaxKind::TemplateExpression | SyntaxKind::TemplateSpan, _) => {
            "a value in a template is written `` `text ${value} text` ``: close each `${` with `}`"
        }
        (SyntaxKind::TypeAssertionExpression, _) => "a cast is written `value as T`",
        (SyntaxKind::ComputedPropertyName, _) => "a computed field is written `{ [key]: value }`",
        (SyntaxKind::PropertyAccessExpression, "") => {
            "a member is read by its name: `object.name`, `object?.name`, or `object[key]` for a computed one"
        }
        (SyntaxKind::ElementAccessExpression, "" | "]") => "an element is read as `items[index]`",
        (SyntaxKind::ParenthesizedExpression, ")") => "each `(` is closed by a `)`",
        (SyntaxKind::CallExpression | SyntaxKind::NewExpression, "," | ")" | "") => {
            "arguments are written `name(a, b)`, with `,` between two"
        }
        (SyntaxKind::ArrayLiteralExpression, _) => {
            "an array is written `[a, b]`, with `,` between two elements"
        }
        (
            SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment,
            _,
        ) => {
            "an object is written `{ name: value, other: value }`, with `:` before each value and `,` between two fields"
        }
        (SyntaxKind::ObjectBindingPattern | SyntaxKind::BindingElement, _) => {
            "a pattern is written `const { name, other: alias } = value;`, of an array `const [first, second] = items;`"
        }
        (SyntaxKind::ArrayBindingPattern, _) => {
            "a pattern of an array is written `const [first, second] = items;`"
        }
        _ => return None,
    })
}
