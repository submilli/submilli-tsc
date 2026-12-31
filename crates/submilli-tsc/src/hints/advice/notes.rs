//! What to do about each of the pin's errors that no other family of hints
//! takes (DIA-005): a note a code, with the message's own arguments in it.
//!
//! A note says how to repair the error, or, where the message leaves it
//! out, why the program is wrong and which of its two sides to change. It
//! recommends only what `submilli` mode takes: no `any`, no `async`, no
//! generator, no `declare`, no `default` export, no `namespace`, no symbol, no
//! variable without its value.

use crate::global_scope::{LIBRARY_DIRECTORY, RESERVED_PREFIX};

/// The longest message argument a note repeats, in bytes: a longer one (the
/// text of a large type) is written `…`, as the message has it already, and
/// so is one with a name the renderer makes, which no program can write.
const REPEATED: usize = 80;

/// The note of each code, by code. `{0}` to `{3}` are the arguments of the
/// pin's message.
pub(super) const NOTES: &[(i32, &str)] = &[
    (
        1002,
        "end the string with the quote it starts with, on the same line: a string of several lines is a template, `` `…` ``",
    ),
    (
        1003,
        "write a name here: a letter, `_` or `$`, then letters and digits; a reserved word is no name",
    ),
    (
        1005,
        "write the token the message names before this one, or remove what stands in its place",
    ),
    (
        1006,
        "remove the reference: a file does not refer to itself",
    ),
    (1009, "remove the comma before the closing bracket"),
    (1010, "end the comment with `*/`"),
    (
        1011,
        "write the key or the index between the brackets: `items[0]`",
    ),
    (
        1012,
        "remove this token, or write the one the construct needs here",
    ),
    (
        1013,
        "remove the comma after the rest element: it is the last",
    ),
    (
        1014,
        "move the rest parameter to the end of the list: it takes every argument that is left",
    ),
    (
        1015,
        "remove the `?`: a parameter with a default value may be left out already",
    ),
    (
        1016,
        "make this parameter optional too (`name?: T`), give it a default value (`name: T = …`), or move it before the optional ones",
    ),
    (
        1017,
        "write one plain parameter, the key: `[key: string]: T`",
    ),
    (
        1018,
        "remove the modifier: an index signature is written `[key: string]: T;`",
    ),
    (
        1019,
        "remove the `?`: `[key: string]: T` says nothing of which keys are there",
    ),
    (
        1020,
        "remove the value: an index signature gives the type of the keys alone, `[key: string]: T`",
    ),
    (1021, "write the type of the values: `[key: string]: T`"),
    (
        1022,
        "write the type of the key, `string` or `number`: `[key: string]: T`",
    ),
    (
        1024,
        "remove `readonly`: only a field, a parameter of a constructor or an index signature takes it",
    ),
    (1025, "remove the `,` after the key: `[key: string]: T`"),
    (1028, "keep one of `public`, `private` and `protected`"),
    (1029, "write `{0}` before `{1}`"),
    (1030, "remove the second `{0}`"),
    (1031, "remove `{0}`: this member does not take it"),
    (
        1034,
        "call the parent's constructor with `super(…)` in the constructor of a subclass, or a parent's method with `super.method(…)`",
    ),
    (
        1035,
        "name the module by its package where it is imported: a script or a package declares no module by a text",
    ),
    (
        1036,
        "remove the statement, or the `declare` of the block around it: a `declare` holds declarations alone",
    ),
    (
        1038,
        "remove the inner `declare`: what is around it is a declaration already",
    ),
    (
        1039,
        "remove the value: a `declare` gives the type alone, `declare const name: T;`",
    ),
    (
        1040,
        "remove `{0}`: what a `declare` describes takes no such modifier",
    ),
    (1042, "remove `{0}`: this declaration does not take it"),
    (
        1044,
        "remove `{0}`: a declaration of a module takes `export` alone",
    ),
    (1046, "write `export` before the declaration"),
    (
        1047,
        "remove the `?`: a rest parameter that gets no argument is an empty array",
    ),
    (
        1048,
        "remove the default value: a rest parameter that gets no argument is an empty array",
    ),
    (
        1049,
        "give the setter one parameter, the value assigned: `set name(value: T) { … }`",
    ),
    (
        1051,
        "remove the `?`: an assignment always passes the setter a value",
    ),
    (
        1052,
        "remove the default value: an assignment always passes the setter a value",
    ),
    (
        1053,
        "remove the `...`: an assignment passes the setter one value",
    ),
    (
        1054,
        "remove the parameters: a getter is read as a field, with no arguments. What needs an argument is a method",
    ),
    (
        1058,
        "return a plain value, or an object without a member `then`",
    ),
    (
        1059,
        "return a value of a class with a method `then`, or a plain value",
    ),
    (
        1060,
        "declare `then(done: (value: T) => void)`, or read the value itself: calls return their values directly here",
    ),
    (
        1061,
        "give the member a value: only a member after one with a number may leave it out",
    ),
    (
        1062,
        "give the callback of `then` another parameter type than the object itself",
    ),
    (
        1063,
        "name what the namespace gives by `export` before each declaration",
    ),
    (
        1064,
        "remove `async`: the function returns its value directly",
    ),
    (
        1066,
        "write a text, a number or an operation of them as the member's value",
    ),
    (
        1068,
        "a class body holds fields (`name: T = value;`), methods (`name(a: A): R { … }`), accessors and a constructor: move other statements into one of its methods",
    ),
    (
        1070,
        "remove `{0}`: a member of a type has no such modifier",
    ),
    (
        1071,
        "remove `{0}`: an index signature has no such modifier",
    ),
    (1079, "remove `{0}` before the `import`"),
    (
        1084,
        "remove the `/// <reference …>`: a package is imported by `import`",
    ),
    (
        1089,
        "remove `{0}`: a constructor is called with `new`, and always belongs to the class",
    ),
    (1090, "remove `{0}` from the parameter"),
    (1091, "declare one name: `for (const key in object) { … }`"),
    (
        1092,
        "declare the type parameters on the class: `class Name<T> { constructor(…) { … } }`",
    ),
    (
        1093,
        "remove the return type: a constructor always gives the instance",
    ),
    (
        1094,
        "remove the type parameters: an accessor uses those of its class",
    ),
    (1095, "remove the return type: a setter returns nothing"),
    (1096, "write one parameter, the key: `[key: string]: T`"),
    (
        1097,
        "name at least one type or class after `{0}`, or remove it",
    ),
    (
        1098,
        "name a type parameter between `<` and `>`, or remove both",
    ),
    (
        1099,
        "write the type arguments between `<` and `>`, or remove both",
    ),
    (
        1100,
        "rename it: `{0}` has a meaning of its own in strict mode",
    ),
    (1101, "name the object at each read: `object.field`"),
    (1102, "assign `undefined` to the variable"),
    (
        1103,
        "loop with `for (const item of items)`: calls return their values directly here",
    ),
    (
        1104,
        "write `continue` inside a loop, or leave the function with `return`; a callback skips an item with `return`",
    ),
    (
        1105,
        "write `break` inside a loop or a `switch`; a callback cannot end the loop that calls it: use `for…of`",
    ),
    (
        1106,
        "rename the variable, or write it in parentheses: `for ((async) of items)`",
    ),
    (
        1107,
        "a function inside the loop cannot leave it: use `return` in the function, or a `for…of` loop in place of the callback",
    ),
    (
        1108,
        "wrap the body in a function: `function name(): R { return …; }`",
    ),
    (
        1109,
        "write a value here (a literal, a name, a call), or remove the operator or the comma before it",
    ),
    (
        1110,
        "write a type after the `:`, as `number` or `string[]`, or remove the `:`",
    ),
    (
        1113,
        "keep one `default` clause: move the other's statements into it, or into a `case`",
    ),
    (1114, "rename one of the labels"),
    (
        1115,
        "`continue` may name the label of a loop around it alone",
    ),
    (
        1116,
        "`break` may name the label of a statement around it alone",
    ),
    (
        1117,
        "remove one of the two: the last one wins, so the first has no effect",
    ),
    (1118, "keep one getter and one setter of each name"),
    (
        1119,
        "keep the field or the accessor, or give one another name",
    ),
    (1120, "remove the modifiers before the export"),
    (
        1121,
        "write `{0}`, or remove the leading zeros for a decimal number",
    ),
    (1123, "name a variable: `const name = value;`"),
    (1124, "write a digit here: `1e10`, `1e-3`"),
    (
        1125,
        "write hexadecimal digits here (0-9, a-f): `0xff`, `\"\\u00e9\"`, `\"\\u{1f600}\"`",
    ),
    (
        1126,
        "the text ends before the construct does: write the rest of it",
    ),
    (
        1127,
        "remove the character: a name, an operator or a literal is of plain ASCII punctuation and letters, and a comment starts with `//`",
    ),
    (
        1128,
        "a statement starts here: remove a `}` or `)` too many, or the token that belongs to no statement",
    ),
    (1129, "write a statement here, or `{}` for none"),
    (
        1130,
        "start each clause of the `switch` with `case value:` or `default:`",
    ),
    (
        1131,
        "write a member of the type here: `name: T;`, `name?: T;` or `method(a: A): R;`",
    ),
    (
        1132,
        "write a member of the enum here: `Name` or `Name = value`, with `,` between two",
    ),
    (
        1134,
        "write the variable's name here: `const name = value;`",
    ),
    (
        1135,
        "write an argument here, or remove the comma before it",
    ),
    (
        1136,
        "write a field of the object here: `name: value`, `name` or `...other`",
    ),
    (1137, "write a value here, or close the array with `]`"),
    (1138, "write a parameter here: `name: T`"),
    (1139, "write a type parameter here: `T` or `T extends Base`"),
    (1140, "write a type between `<` and `>`, or remove both"),
    (1141, "name the module in quotes: `from \"./module\"`"),
    (1142, "keep the expression on the line of its keyword"),
    (
        1144,
        "open the body with `{`: `function name(a: A): R { … }`",
    ),
    (1145, "open the block with `{`"),
    (
        1146,
        "write a declaration here: `function`, `class`, `const`, `let`, `type`, `interface` or `enum`",
    ),
    (
        1147,
        "import the module at the top of the file, outside the namespace",
    ),
    (
        1149,
        "write the file's name by the same case in every import, as it is on disk",
    ),
    (
        1155,
        "give it a value: `{0} name: T = value;`. A variable that gets its value later is a `let`",
    ),
    (1156, "wrap the declaration in braces: `{ {0} … }`"),
    (
        1160,
        "end the template with a backquote, and each `${` in it with `}`",
    ),
    (
        1161,
        "end the regular expression with `/`, on the same line; a `/` in it is written `\\/`",
    ),
    (
        1162,
        "remove the `?`: a field an object may lack is optional in its type, and is left out of the object",
    ),
    (
        1163,
        "remove the `yield`: collect the values in an array, `items.push(value);`, and return it",
    ),
    (
        1164,
        "write the member's name as it is: `enum E { Name = \"value\" }`",
    ),
    (
        1165,
        "write the key as a text (`\"name\"`), or by a `const` whose value is one",
    ),
    (
        1166,
        "write the key as a text (`\"name\"`), or by a `const` whose value is one",
    ),
    (
        1168,
        "write the key as a text (`\"name\"`), or by a `const` whose value is one",
    ),
    (
        1169,
        "write the key as a text (`\"name\"`), or by a `const` whose value is one; for any key, write `[key: string]: T`",
    ),
    (
        1170,
        "write the key as a text (`\"name\"`), or by a `const` whose value is one; for any key, write `[key: string]: T` or `Record<K, T>`",
    ),
    (
        1171,
        "write one expression between the brackets: `{ [key]: value }`",
    ),
    (
        1172,
        "keep one `extends` clause; an interface lists several types after it",
    ),
    (1173, "write `extends` before `implements`"),
    (
        1174,
        "extend one class: share the rest by `implements` of interfaces, or by fields",
    ),
    (
        1175,
        "list every type after one `implements`, with `,` between two",
    ),
    (
        1176,
        "an interface has `extends` alone: list its bases after it",
    ),
    (1177, "write binary digits here: `0b1010`"),
    (1178, "write octal digits here (0-7): `0o17`"),
    (1179, "write the `{` that starts the block"),
    (
        1180,
        "name a field to read: `{ name }`, `{ name: other }` or `...rest`",
    ),
    (
        1181,
        "name an element to read: `[first, second]` or `...rest`",
    ),
    (
        1182,
        "give the pattern a value to read from: `const { name } = value;`",
    ),
    (
        1183,
        "remove the body, or the `declare` before it: a `declare` describes what is written elsewhere",
    ),
    (
        1184,
        "remove the modifier: `export` stands before a declaration at the top level of a module alone",
    ),
    (
        1185,
        "keep one side of the merge conflict, and remove the lines `<<<<<<<`, `=======` and `>>>>>>>`",
    ),
    (
        1186,
        "remove the default value: a rest element always has a value",
    ),
    (
        1187,
        "take the parameter by a name, and read its fields in the constructor's body",
    ),
    (1188, "declare one variable in the head of the loop"),
    (
        1189,
        "remove the initial value: the loop gives the variable each key",
    ),
    (
        1190,
        "remove the initial value: the loop gives the variable each item",
    ),
    (1191, "remove the modifier before the `import`"),
    (
        1192,
        "import what the module exports by name: `import { name } from {0};`",
    ),
    (1193, "remove the modifier before the `export`"),
    (
        1194,
        "write `export` before each declaration of the namespace",
    ),
    (
        1195,
        "give the default a name in its own module, `export const name = …;`, then `export { name } from \"./module\";`",
    ),
    (
        1196,
        "remove the type (`catch (error)`), and test the value with `instanceof` in the block",
    ),
    (
        1197,
        "remove the initial value: the `catch` clause gives the variable the error thrown",
    ),
    (
        1198,
        "write a code point of at most `10FFFF` between the braces",
    ),
    (1199, "end the escape with `}`: `\"\\u{1f600}\"`"),
    (1200, "write `=>` on the line of the parameters' `)`"),
    (
        1202,
        "write `import * as name from \"package\";` or `import { name } from \"package\";`",
    ),
    (
        1203,
        "write `export` before the declaration, or `export { name };`: a module gives its exports by their names",
    ),
    (
        1209,
        "call the constructor itself: `new {0}()`; `?.` has no meaning after `new`, whose class is always there",
    ),
    (1210, "rename it: `{0}` is reserved in a class"),
    (1211, "name the class: `class Name { … }`"),
    (1212, "rename it, for example `{0}Value`"),
    (1213, "rename it, for example `{0}Value`"),
    (1214, "rename it, for example `{0}Value`"),
    (1215, "rename it, for example `{0}Value`"),
    (1221, "remove the `*`: a generator needs a body"),
    (1222, "remove the `*`: a generator needs a body"),
    (1223, "remove one of the two tags"),
    (
        1224,
        "declare the return type of the function a type predicate: `value is T`",
    ),
    (
        1225,
        "name one of the function's own parameters before `is`",
    ),
    (
        1226,
        "make the two predicates name the same type, or the first a narrower one",
    ),
    (
        1227,
        "name the parameter of the predicate at the same place in both functions",
    ),
    (
        1228,
        "write `boolean` here: `name is T` is the return type of a function that tests its parameter `name`",
    ),
    (
        1229,
        "take the parameter by a name of its own, without `...`",
    ),
    (
        1230,
        "take the parameter by a name of its own, not by a pattern",
    ),
    (
        1231,
        "move the export to the top of the file, outside every block",
    ),
    (1232, "move the `import` to the top level of the module"),
    (
        1233,
        "move the `export` to the top of the file, or write it before the declaration itself",
    ),
    (
        1234,
        "write what the module exports in a file of its own, and import it",
    ),
    (
        1235,
        "write the names it holds in a module, a file of its own, or in an object, `const name = { … };`",
    ),
    (
        1242,
        "write `abstract` before a class, or a member of an abstract class",
    ),
    (1243, "remove `{0}` or `{1}`: a member has one of them"),
    (
        1244,
        "give the method a body, or declare the class `abstract` too",
    ),
    (
        1245,
        "remove the body, which a subclass writes, or the `abstract`",
    ),
    (
        1246,
        "remove the initial value: a member of an interface has only a type",
    ),
    (
        1247,
        "remove the initial value: a member of a type has only a type",
    ),
    (
        1248,
        "remove `{0}`: a field of a class is written `name: T = value;`",
    ),
    (
        1253,
        "write `abstract` before `class` too, or give the field a value",
    ),
    (
        1254,
        "write a text or a number as the value, or its type: `declare const name: T;`",
    ),
    (
        1255,
        "remove the `!`, and give the variable its value where it is declared: `let name: T = value;`",
    ),
    (
        1257,
        "make this element optional too (`T?`), or move it before the optional ones",
    ),
    (
        1258,
        "move the export to the top of the file, outside every block",
    ),
    (1260, "write the word without `\\u` escapes"),
    (
        1261,
        "write the file's name by the same case in every import, as it is on disk",
    ),
    (1262, "rename it, for example `{0}Value`"),
    (1263, "remove the `!`: the variable has an initial value"),
    (
        1264,
        "remove the `!`, and give the variable its value where it is declared: `let name: T = value;`",
    ),
    (
        1265,
        "keep one rest element: join the two in an array of the union",
    ),
    (1266, "remove the `?` of the element after the rest"),
    (
        1267,
        "remove the value, which each subclass gives, or remove `abstract`",
    ),
    (
        1268,
        "write the key's type as `string` or `number`; for keys of one of a few names, use `Record<Keys, T>`",
    ),
    (
        1273,
        "remove `{0}` before the type parameter: of a function, only `const` stands there",
    ),
    (
        1274,
        "remove `{0}`: it is for the type parameter of a class, an interface or a type",
    ),
    (1275, "remove `accessor`: only a field of a class takes it"),
    (1276, "remove the `?`: an `accessor` always has its value"),
    (
        1277,
        "remove `{0}`: it is for the type parameter of a function, a method or a class",
    ),
    (1300, "read each member through the object, `object.name`"),
    (
        1308,
        "remove the `await`: calls return their values directly",
    ),
    (
        1312,
        "write `:` between a field and its value: `{ name: value }`",
    ),
    (
        1313,
        "remove the `;` after the `if (…)`: it is the whole body, so the block after it always runs",
    ),
    (
        1314,
        "remove the `export as namespace`: a module gives its exports by `export` before each",
    ),
    (
        1315,
        "remove the `export as namespace`: a module is read through its imports",
    ),
    (
        1316,
        "remove the `export as namespace`: a module gives its exports by `export` before each",
    ),
    (
        1317,
        "declare the field in the class, and assign it from the rest parameter in the constructor",
    ),
    (1318, "remove the body, or the `abstract`"),
    (1319, "export by name: `export const name = value;`"),
    (
        1320,
        "remove the `await`, or the member `then` of the value's type",
    ),
    (
        1321,
        "yield a plain value, or remove the member `then` of its type",
    ),
    (
        1322,
        "yield plain values, or remove the member `then` of their type",
    ),
    (
        1325,
        "write the module's name as the one argument: `import(\"package\")`",
    ),
    (
        1326,
        "import at the start of the file: `import { name } from \"package\";`",
    ),
    (1327, "write the text between double quotes"),
    (
        1328,
        "write a text, a number, `true`, `false`, `null`, an object or an array",
    ),
    (
        1330,
        "write `readonly` before the member, or use a text as its key",
    ),
    (
        1331,
        "write `static readonly` before the field, or use a text as its key",
    ),
    (
        1332,
        "write `string` for the type of a key, or a literal type: `const key = \"name\";`",
    ),
    (
        1333,
        "write `string` for the type of a key, or a literal type: `const key = \"name\";`",
    ),
    (
        1334,
        "write `string` for the type of a key, or a literal type: `const key = \"name\";`",
    ),
    (
        1335,
        "write `string` for the type of a key, or a literal type: `const key = \"name\";`",
    ),
    (
        1337,
        "map the keys instead: `{ [K in Keys]: T }` or `Record<Keys, T>`; an index signature takes `string` or `number`",
    ),
    (
        1338,
        "write it after `extends` in a conditional type: `T extends (infer U)[] ? U : never`",
    ),
    (
        1339,
        "write `typeof import(…)` for the module's type; a value of it is read through `import * as name from …`",
    ),
    (
        1340,
        "write `typeof import(\"{0}\")` for the type of the module, or `import(\"{0}\").Name` for a type it exports",
    ),
    (
        1341,
        "remove `get` or `set`: the constructor is written `constructor(a: A) { … }`",
    ),
    (
        1344,
        "write the label before a loop alone: `outer: for (…) { … }`",
    ),
    (
        1345,
        "the call returns nothing to test: call a function that returns a value, or compare what the call changed",
    ),
    (
        1346,
        "remove the `\"use strict\"`: the program is strict already",
    ),
    (
        1347,
        "remove the `\"use strict\"`: the program is strict already",
    ),
    (
        1351,
        "write a space or an operator after the number: a name starts with a letter, and a unit is no part of a number",
    ),
    (1352, "write the integer out: `1000n`, not `1e3n`"),
    (1353, "remove the fraction, or the `n` for a `number`"),
    (
        1354,
        "`readonly` stands before an array or a tuple type: `readonly T[]`, `readonly [A, B]`; for the fields of an object, write `readonly` before each, or `Readonly<T>`",
    ),
    (
        1355,
        "write `as const` after a literal alone: a name's value is no literal",
    ),
    (
        1357,
        "write `,` between two members of the enum, or `= value` after the name",
    ),
    (
        1358,
        "call the function by its name with no `?.` before the template, after a test that it is there",
    ),
    (1359, "rename it, for example `{0}Value`"),
    (
        1360,
        "write a value of the type after `satisfies`, or name the type the value has",
    ),
    (1361, "import the value too: remove `type` from the import"),
    (
        1362,
        "export the value itself where it is declared, `export { {0} };` for `export type { {0} };`, or use `{0}` in types alone",
    ),
    (
        1363,
        "write two imports: `import type Name from …;` and `import type { Other } from …;`",
    ),
    (
        1368,
        "remove the `*`: a constructor gives the instance alone",
    ),
    (
        1375,
        "remove the `await`: calls return their values directly",
    ),
    (
        1379,
        "write `export` in place of `export type` where it is declared, or name it only in types",
    ),
    (
        1380,
        "write `import` in place of `import type`, or name it only in types",
    ),
    (
        1385,
        "write the function type in parentheses: `(() => T) | U`",
    ),
    (
        1386,
        "write the constructor type in parentheses: `(new () => T) | U`",
    ),
    (
        1387,
        "write the function type in parentheses: `(() => T) & U`",
    ),
    (
        1388,
        "write the constructor type in parentheses: `(new () => T) & U`",
    ),
    (1389, "rename it, for example `{0}Value`"),
    (
        1390,
        "rename the parameter: `{0}` is a word of the language",
    ),
    (1392, "write `import type { Name } from \"package\";`"),
    (
        1431,
        "loop with `for (const item of items)`: calls return their values directly",
    ),
    (1433, "write `this: T` alone, first of the parameters"),
    (
        1434,
        "the word starts no statement: check its spelling, put `;` before it if a statement ends there, or an operator or a quote if it belongs to the one before",
    ),
    (
        1435,
        "write `{0}` if that is the word meant; two names in a row need an operator, a `,` or a `;` between them",
    ),
    (
        1436,
        "write the decorator first, before `public`, `static` and the name",
    ),
    (
        1437,
        "write the names it holds in a module, a file of its own, or in an object, `const name = { … };`",
    ),
    (1438, "name the interface: `interface Name { … }`"),
    (1439, "write the name of the type: `type Name = T;`"),
    (
        1440,
        "declare the variable by itself: `const name: T = value;`",
    ),
    (
        1441,
        "write the type alone: a call is no type. For the type a function gives, write `ReturnType<typeof name>`",
    ),
    (
        1442,
        "write `=` before the field's initial value: `name: T = value;`",
    ),
    (
        1443,
        "write the module in a file of its own, or `module: value` for a field of that name",
    ),
    (
        1451,
        "read it as a member: `this.#name` in the class, `#name in value` for a test",
    ),
    (
        1453,
        "remove `resolution-mode`: a module is resolved in one way alone",
    ),
    (
        1454,
        "remove `resolution-mode`: a module is resolved in one way alone",
    ),
    (
        1472,
        "add a `catch (error) { … }` or a `finally { … }` after the block",
    ),
    (
        1477,
        "write the parentheses around it: `(name<T>).field`; for a call, the type arguments go before its `(`",
    ),
    (1478, "write a name or a text here"),
    (1487, "write `{0}`"),
    (
        1488,
        "write the character itself, or `\\u` and its four digits",
    ),
    (1489, "remove the leading zeros: `8`, not `08`"),
    (1490, "save the file as UTF-8 text"),
    (1491, "remove `{0}` before the `using`"),
    (
        1492,
        "declare one name, and read its fields in the next statement",
    ),
    (
        1493,
        "declare the key by `const`: `for (const key in object) { … }`",
    ),
    (
        1494,
        "declare the key by `const`: `for (const key in object) { … }`",
    ),
    (1495, "remove `{0}` before the `await using`"),
    (
        1499,
        "use the flags `g`, `i`, `m`, `s`, `u` and `y` alone; a `/` in the expression itself is written `\\/`",
    ),
    (1500, "write the flag once"),
    (1502, "keep one of the flags `u` and `v`"),
    (
        1504,
        "write a flag after the `-`, as in `(?-i:…)`, or remove the `-`",
    ),
    (
        1505,
        "write the count `{min,max}` with the smaller number first, or escape the brace: `\\{`",
    ),
    (1506, "write the smaller number first: `{1,3}`"),
    (
        1507,
        "write a character or a group before `*`, `+` or `?`, or escape it: `\\*`",
    ),
    (1508, "write `\\{0}` for the character itself"),
    (
        1509,
        "write the flag after the pattern, `/…/g`: only `i`, `m` and `s` hold for a part",
    ),
    (
        1510,
        "write the group's name: `\\k<name>`, of a group `(?<name>…)`",
    ),
    (1511, "write each choice apart: `(?:ab|cd)`"),
    (1512, "write the character by its code: `\\x0A`"),
    (
        1513,
        "write the escape the character needs, or the character itself",
    ),
    (1514, "write a name after `\\k`: `\\k<name>`"),
    (1515, "give each group a name of its own"),
    (
        1516,
        "write a single character on each side of the `-`, or escape it: `\\-`",
    ),
    (
        1517,
        "write the range from the smaller character to the greater: `[a-z]`",
    ),
    (1518, "write what is excluded as characters alone"),
    (
        1519,
        "write each operator in a class of its own, or the choice as `(?:a|b)`",
    ),
    (
        1520,
        "write a character or a class on each side of the operator",
    ),
    (1521, "write the texts in braces: `\\q{abc|d}`"),
    (1522, "write one of the two characters, or `\\` before each"),
    (
        1523,
        "write the property's name: `\\p{Letter}`, `\\p{Script=Greek}`",
    ),
    (
        1524,
        "write a name of Unicode's: `\\p{Letter}`, `\\p{Number}`, `\\p{Script=Greek}`",
    ),
    (1525, "write the value after the `=`: `\\p{Script=Greek}`"),
    (
        1526,
        "write a value of Unicode's: `\\p{Script=Greek}`, `\\p{General_Category=Letter}`",
    ),
    (
        1527,
        "write the property's name: `\\p{Letter}`, `\\p{Script=Greek}`",
    ),
    (1528, "write a property of single characters: `\\p{Emoji}`"),
    (
        1529,
        "write a name of Unicode's: `\\p{Letter}`, `\\p{Number}`, `\\p{Script=Greek}`",
    ),
    (1530, "add the flag `u`: `/\\p{Letter}/u`"),
    (1531, "write `\\p{…}` with the property between the braces"),
    (
        1532,
        "name one of the groups of the expression: `(?<name>…)` declares one",
    ),
    (
        1533,
        "refer to one of the groups of the expression, counted from 1, or write `\\\\` for a backslash",
    ),
    (
        1534,
        "write the text again, or test the parts in code: the expression has no group before this",
    ),
    (
        1535,
        "remove the backslash: the character has no meaning of its own",
    ),
    (
        1536,
        "write the character by its code, `\\x01`, or take it out of the class",
    ),
    (
        1537,
        "write the character by its code, `\\x31`, or move the reference out of the brackets",
    ),
    (1538, "add the flag `u`, or write the character itself"),
    (
        1539,
        "write the key as a text or a number: `{ \"1\": value }`",
    ),
    (
        1540,
        "put the declarations in a module of their own, or in an object",
    ),
    (1545, "declare it with `const`"),
    (
        1546,
        "remove the declaration: it runs code, and a `declare` describes a type alone",
    ),
    (1547, "write the clause's body in braces: `case 1: { … }`"),
    (1548, "write the clause's body in braces: `case 1: { … }`"),
    (
        1550,
        "declare the module in a file of its own, and import it by its path",
    ),
    (1551, "remove the `with { … }`"),
    (1552, "write fields alone: `{ name: \"text\" }`"),
    (
        1553,
        "remove the `with { … }`: a module is imported by its name alone",
    ),
    (1554, "write the name as a word or a text"),
    (1555, "write the type as a text: `name: \"text\"`"),
    (
        1556,
        "remove the `with { … }`: a module is imported by its name alone",
    ),
    (
        1557,
        "remove the `with { … }`: a module is imported by its name alone",
    ),
    (1558, "remove `readonly`"),
    (
        2206,
        "remove the `type` before the name: `import type` makes every name it lists a type",
    ),
    (
        2207,
        "remove the `type` in the braces: the one before them is of each name",
    ),
    (
        2300,
        "rename one of the two, or remove the one that is not used: `{0}` is declared twice in this scope",
    ),
    (
        2301,
        "rename the parameter of the constructor, or set the field in the constructor",
    ),
    (
        2302,
        "declare a type parameter on the static member itself, `static name<T>(…)`: it belongs to no instance, so the class's has no type there",
    ),
    (2303, "import each name from the module that declares it"),
    (
        2304,
        "declare or import `{0}` first, or correct its spelling",
    ),
    (2305, "import a name the module exports"),
    (
        2306,
        "write `export` before what the module gives: a file with no `import` or `export` is no module",
    ),
    (2307, "import a module the program has"),
    (
        2308,
        "name each export: `export { name } from \"./module\";`, by another name where two are alike: `export { name as other } from …`",
    ),
    (
        2309,
        "export by name alone: `export { name };` in place of `export =`",
    ),
    (
        2310,
        "remove one `extends` of the cycle: move what the types share to one they all extend",
    ),
    (2311, "remove `await`: calls return their values directly"),
    (
        2312,
        "extend an interface, or a type of an object: for a union, write `type Name = Union & { … }`",
    ),
    (
        2313,
        "constrain it by a type of its own (`T extends { … }`), not by a parameter that depends on it",
    ),
    (
        2314,
        "write the type arguments: {1} between `<` and `>` after the name",
    ),
    (
        2315,
        "remove the type arguments: `{0}` declares no type parameter",
    ),
    (
        2320,
        "declare the member that differs in `{0}` itself, with a type that fits both `{1}` and `{2}`",
    ),
    (
        2321,
        "write the types out in fewer steps, or cast the value (`value as T`)",
    ),
    (
        2322,
        "give a value of the type `{1}`, or declare the place to take `{0}` too",
    ),
    (
        2323,
        "export the name once: remove the `export` of the declaration, or the name from the `export { … }`",
    ),
    (2331, "read the module's names without `this`"),
    (2332, "pass the value as a parameter"),
    (2334, "read the class by its name: `Name.member`"),
    (
        2335,
        "remove the `super`, or give the class a parent: `class Name extends Parent`",
    ),
    (
        2336,
        "compute the argument from the constructor's parameters",
    ),
    (
        2337,
        "call `super(…)` in the constructor's own body: a function nested in it, or another method, cannot",
    ),
    (
        2338,
        "use `super` in a method, an accessor or a constructor alone",
    ),
    (
        2339,
        "read a member the type declares, or narrow the value to a type that has `{0}` first",
    ),
    (
        2340,
        "call the parent's method, `super.method(…)`: a field is read by `this.name`",
    ),
    (
        2341,
        "read it in a method of `{1}`, or remove `private` from the declaration",
    ),
    (
        2344,
        "pass a type that fits `{1}`, or widen the parameter's constraint where it is declared",
    ),
    (2345, "pass a value of the type `{1}`"),
    (
        2347,
        "give the called function a type first: a value of no type takes no type arguments",
    ),
    (2348, "construct the value with `new`"),
    (
        2349,
        "remove the call for a value that is no function: read it by its name, or call one of its methods",
    ),
    (
        2350,
        "call it without `new`: it is a function that returns a value",
    ),
    (
        2351,
        "construct a class with `new`: for another value, remove the `new`",
    ),
    (
        2352,
        "write the type the value has, or cast through `unknown`: `value as unknown as {1}`",
    ),
    (2353, "remove `{0}`, or declare it in the type"),
    (
        2355,
        "return a value of the declared type at the end of the body, or declare the type `void`",
    ),
    (
        2356,
        "give the operator a `number` or a `bigint`: convert a string with `Number(value)`",
    ),
    (
        2357,
        "keep the value in a variable or a field, and write `name++`, `object.field++` or `items[index]++`",
    ),
    (
        2358,
        "test an object, or a value of type `unknown`, with `instanceof`: a primitive is tested with `typeof value === \"string\"`",
    ),
    (
        2359,
        "write a class after `instanceof`: an interface or a type is gone at run time, so test a field of the value (`\"name\" in value`)",
    ),
    (
        2362,
        "give the operator numbers on both sides: convert a string with `Number(value)`, and test for `undefined` first",
    ),
    (
        2363,
        "give the operator numbers on both sides: convert a string with `Number(value)`, and test for `undefined` first",
    ),
    (
        2364,
        "assign to a variable, a field (`object.field = value`) or an element (`items[index] = value`)",
    ),
    (
        2365,
        "convert one side to the type of the other: `Number(value)`, `BigInt(value)`, or `String(value)` to join texts",
    ),
    (
        2366,
        "return a value on every path, or add `| undefined` to the declared type",
    ),
    (
        2367,
        "the test never holds: compare values of the same type, converting one side with `Number(value)` or `String(value)`, or correct the literal",
    ),
    (
        2368,
        "rename the type parameter: `{0}` is the name of a type",
    ),
    (
        2369,
        "move the modifier to a parameter of a constructor with a body, or declare a field",
    ),
    (2370, "write the type of an array: `...items: T[]`"),
    (
        2371,
        "remove the default value: only a function with a body has one",
    ),
    (
        2372,
        "use another value as the default: the parameter has none of its own yet",
    ),
    (
        2373,
        "declare `{1}` before `{0}`: default values are computed from left to right",
    ),
    (
        2374,
        "keep one index signature for the keys `{0}`, with a union of the two types of value",
    ),
    (
        2375,
        "leave the field out where it has no value, or add `| undefined` to its declared type",
    ),
    (
        2376,
        "call `super(…)` as the first statement of the constructor",
    ),
    (2377, "call the parent's constructor first: `super(…);`"),
    (2378, "add a `return` with the value the getter reads"),
    (
        2379,
        "leave the field out where it has no value, or add `| undefined` to its declared type",
    ),
    (
        2383,
        "write `export` before every one of the overloads, or none",
    ),
    (
        2384,
        "write the overloads alike: all with a body elsewhere, or none",
    ),
    (
        2385,
        "write the same of `public`, `private` and `protected` before every overload",
    ),
    (2386, "write `?` after the name of every overload, or none"),
    (2387, "write `static` before every overload"),
    (2388, "remove `static` from the overload"),
    (2389, "name the implementation `{0}`, as the overloads"),
    (2390, "give the constructor a body: `constructor(…) { … }`"),
    (
        2391,
        "give the function a body, `{ … }`, right after its declaration; for a type alone, write `type Name = (a: A) => R`",
    ),
    (
        2392,
        "keep one constructor, with optional parameters or default values for what the others leave out; other ways to build the object are static methods",
    ),
    (
        2393,
        "rename one of the two functions, or remove one: a function has one body, and takes other arguments by optional parameters or a union",
    ),
    (
        2394,
        "make the implementation's parameters and result take those of every overload, or correct the overload",
    ),
    (
        2395,
        "write `export` before both declarations of `{0}`, or before none; if they are two things, rename one",
    ),
    (2397, "rename it: `{0}` is a global of the runtime"),
    (
        2398,
        "rename the parameter: a class has a `constructor` already",
    ),
    (
        2401,
        "call `super(…)` as a statement of its own in the constructor's body, not in a block",
    ),
    (
        2403,
        "give both declarations of `{0}` the same type, or rename one",
    ),
    (2404, "remove the type: the loop's variable is a `string`"),
    (
        2405,
        "loop with a `string` variable: `for (const key in object)` gives the keys, as text",
    ),
    (2406, "loop with a variable: `for (const key in object)`"),
    (
        2407,
        "loop over an object with `for…in`; the items of an array are `for (const item of items)`",
    ),
    (2408, "remove the value: a setter returns nothing"),
    (
        2409,
        "return nothing from the constructor: the result is the instance",
    ),
    (2410, "name the object at each read: `object.field`"),
    (
        2411,
        "give `{0}` a type that fits `{3}`, or widen the index signature to a union with its type (`[key: string]: {3} | …`)",
    ),
    (
        2412,
        "leave the field out where it has no value, or add `| undefined` to its declared type",
    ),
    (
        2413,
        "make the type of the `{0}` keys fit the one of the `{2}` keys: an index by a number is one by its text too",
    ),
    (
        2414,
        "rename the class: `{0}` is the name of a type of the language",
    ),
    (
        2415,
        "write the member that differs as `{1}` declares it: its type, and whether it is `private` or `static`",
    ),
    (
        2416,
        "give `{0}` the type `{2}` declares, or a narrower one: a `{1}` is used wherever a `{2}` is. Else rename it",
    ),
    (
        2417,
        "write the static member that differs as the base class declares it, or rename it",
    ),
    (2418, "give the member the type the key requires"),
    (
        2420,
        "write the members of `{1}` that the class lacks, with the types it declares, or remove them from `{1}`",
    ),
    (
        2422,
        "name an interface or the type of an object after `implements`; a class is extended: `extends Base`",
    ),
    (2423, "write `{1}` as a method, as `{0}` does"),
    (
        2425,
        "write `{1}` as a field that holds a function, as `{0}` does, or make it a method in both",
    ),
    (
        2426,
        "write `{1}` as an accessor, as `{0}` does, or make it a method in both",
    ),
    (
        2427,
        "rename the interface: `{0}` is the name of a type of the language",
    ),
    (
        2428,
        "write the same type parameters in every declaration of `{0}`, or rename one",
    ),
    (
        2430,
        "give the member that differs a type that fits the one `{1}` declares, or leave it out by `extends Omit<{1}, \"name\">`",
    ),
    (
        2431,
        "rename the enum: `{0}` is the name of a type of the language",
    ),
    (
        2432,
        "give the first member of the second declaration a value, or write every member in one declaration",
    ),
    (
        2433,
        "move the namespace to the file of the class or the function, or rename it",
    ),
    (
        2434,
        "declare the namespace after the class or the function it adds to",
    ),
    (2435, "move the module to a file of its own"),
    (
        2436,
        "write the module in a file at that path, and import it",
    ),
    (
        2437,
        "rename the local declaration, or write the module's name in full",
    ),
    (
        2438,
        "import it by another name: `import * as name from \"package\";`",
    ),
    (2439, "name the package, not a file"),
    (
        2440,
        "import it by another name (`import { {0} as other } from …`), or rename the declaration",
    ),
    (
        2445,
        "read it in a method of `{1}` or of a subclass, or remove `protected` from the declaration",
    ),
    (2446, "read it through an instance of the class itself"),
    (2447, "write `{1}`: `{0}` combines the bits of numbers"),
    (2448, "move the declaration of `{0}` above this use"),
    (
        2449,
        "move the declaration of `{0}` above this use: a class exists only once its declaration has run",
    ),
    (
        2450,
        "move the declaration of `{0}` above this use: an enum exists only once its declaration has run",
    ),
    (
        2451,
        "assign to the first (`{0} = value;`) if it is the same variable and a `let`, else rename one of the two",
    ),
    (2452, "start the name with a letter: `enum E { V1 = 1 }`"),
    (2454, "give `{0}` a value on every path before this read"),
    (
        2456,
        "put the reference to `{0}` in a field or an array, `type {0} = { next: {0} | undefined }`: a type cannot be its own whole meaning",
    ),
    (
        2457,
        "rename the type: `{0}` is the name of a type of the language",
    ),
    (2459, "export `{1}` where it is declared"),
    (2460, "import it by the name it is exported by: `{2}`"),
    (
        2461,
        "spread or destructure an array: convert the value first, by `[...value]` of an iterable or `Object.values(value)`",
    ),
    (
        2462,
        "move the rest element to the end of the pattern: it takes everything that is left",
    ),
    (
        2463,
        "take the parameter by a name, and destructure it in the body once it is tested for `undefined`",
    ),
    (
        2464,
        "compute the key as a `string` or a `number`: `[String(key)]`",
    ),
    (2465, "read the value into a `const` before the class"),
    (2466, "read the value into a `const` before the class"),
    (
        2467,
        "write a constant key, or `[key: string]: T;` for any key: the type parameter is not known where the key is computed",
    ),
    (2469, "convert the symbol first: `String(value)`"),
    (
        2473,
        "write `const` before each of the enum's declarations, or before none",
    ),
    (
        2474,
        "give the member a value the compiler can compute: a number, a string, or arithmetic of both",
    ),
    (
        2475,
        "read a member of the enum (`Name.Member`): a `const enum` has no value of its own",
    ),
    (2476, "write the member by its name: `Name.Member`"),
    (2477, "write a value that is a finite number"),
    (2478, "write a value that is a number"),
    (2480, "rename it: `let` is no name"),
    (2481, "rename one of the two variables"),
    (2483, "remove the type: the variable's is that of the items"),
    (
        2484,
        "export `{0}` once: remove the `export` of the declaration, or the name from the `export { … }`",
    ),
    (2487, "loop with a variable: `for (const item of items)`"),
    (
        2488,
        "use an array, a string, a `Map`, a `Set` or another iterable here: for the values of an object, write `Object.values(value)`; for one value, `[value]`",
    ),
    (
        2489,
        "give the iterator a `next()` that returns `{ value, done }`",
    ),
    (2490, "return `{ value, done }` from `next()`"),
    (
        2491,
        "loop with `for (const key in object)` and read `object[key]`, or with `for (const [key, value] of Object.entries(object))`",
    ),
    (
        2492,
        "rename the declaration: `{0}` is the error the `catch` clause caught",
    ),
    (
        2493,
        "read an index below {1}, or declare the tuple with the element",
    ),
    (2495, "loop over an array: `Array.from(value)`"),
    (
        2498,
        "import what you need by name, and export it: `export { name };`",
    ),
    (
        2499,
        "extend an interface or a class by its name, with type arguments alone",
    ),
    (
        2500,
        "implement an interface or a class by its name, with type arguments alone",
    ),
    (
        2501,
        "name the rest, and read its parts in the next statement",
    ),
    (
        2502,
        "write its type without itself: name the type in an `interface` or a `type`, and use the name",
    ),
    (2503, "import or declare the namespace `{0}` first"),
    (
        2504,
        "loop with `for (const item of items)`: calls return their values directly here",
    ),
    (
        2505,
        "write what the generator gives: `Generator<T>`, or remove the `*`",
    ),
    (
        2506,
        "remove one `extends` of the cycle: a class cannot be its own ancestor",
    ),
    (
        2507,
        "extend a class: for the shape of an interface, `implements` it",
    ),
    (2508, "give the parent the type arguments it takes"),
    (
        2509,
        "extend a class whose constructor returns an object of known members",
    ),
    (2510, "extend a class of one constructor's type"),
    (
        2511,
        "construct one of its subclasses: an abstract class has no instances of its own",
    ),
    (2512, "write `abstract` before every overload"),
    (
        2513,
        "write the method in this class, without `super`: the parent's has no body",
    ),
    (
        2514,
        "write an index of the tuple, counted from 0: its last element has the index of its length less one",
    ),
    (
        2515,
        "write the member in the class, or declare the class `abstract` too",
    ),
    (
        2516,
        "write the overloads of the abstract method one after another",
    ),
    (2517, "assign a class that is not abstract"),
    (2518, "narrow the value by a test of its own type"),
    (2519, "give the object a method `next()`"),
    (2523, "read the value before the function, and pass it"),
    (
        2524,
        "remove `await`: calls return their values directly here",
    ),
    (
        2526,
        "write the class's own name: `this` is a type of an instance's members alone",
    ),
    (
        2528,
        "export each by its name, `export const name = …;`, in place of `default`",
    ),
    (2531, "test the value first: `if (value !== null) { … }`"),
    (
        2532,
        "test the value first: `if (value !== undefined) { … }`",
    ),
    (
        2533,
        "test the value first: `if (value !== null && value !== undefined) { … }`",
    ),
    (
        2534,
        "end with a `throw`, or return the type the function gives",
    ),
    (
        2536,
        "constrain the key by the keys of the type: `K extends keyof T`, and test that the value has it",
    ),
    (
        2537,
        "read a field `{0}` declares by its name, or declare an index signature: `[key: string]: T`",
    ),
    (
        2538,
        "index by a `string` or a `number`: convert the key with `String(key)`, and test it for `undefined` first",
    ),
    (
        2539,
        "assign to a variable: declare one by `let`, or rename one of the two",
    ),
    (
        2540,
        "build a new value with the change, `{ ...value, {0}: next }`, or remove `readonly` from the declaration",
    ),
    (
        2542,
        "copy the value first (`[...items]`, `{ ...object }`) and write to the copy, or remove `readonly` from the declaration",
    ),
    (
        2545,
        "declare the class with its own constructor, in place of a function that extends a type parameter",
    ),
    (
        2547,
        "return a promise of `{ value, done }` from the method",
    ),
    (2550, "read a member the type declares"),
    (2551, "read a member the type declares"),
    (2552, "write `{1}`, or declare `{0}` first"),
    (2554, "pass as many arguments as the function takes: {0}"),
    (
        2555,
        "pass every argument the function requires: {0} or more",
    ),
    (2556, "spread a tuple, or pass each argument"),
    (
        2558,
        "write {0} type arguments, or remove them all and let the call infer them",
    ),
    (
        2559,
        "give the value one of the fields of `{1}`: every one is optional, so a value of none is most likely a mistake",
    ),
    (2560, "call it, or give it one of the fields of `{1}`"),
    (2561, "write `{2}`, or declare `{0}` in the type"),
    (2562, "read the class's type parameter in its members alone"),
    (
        2563,
        "split the function: move parts of the body to functions of their own",
    ),
    (
        2564,
        "give `{0}` an initial value, or assign it in the constructor",
    ),
    (
        2565,
        "assign `this.{0}` before this use, or give the field an initial value",
    ),
    (2566, "write `...rest` without a name before it"),
    (
        2567,
        "rename one of the two: an enum is a value too, and shares its name with nothing but another enum",
    ),
    (
        2571,
        "narrow it first: `typeof value === \"string\"`, `Array.isArray(value)`, or a test of its fields",
    ),
    (2574, "write the type of an array or a tuple after `...`"),
    (2575, "pass the arguments one of the overloads takes"),
    (2576, "read the static member through its class: `Name.{0}`"),
    (
        2577,
        "write the return type without the function itself: name the type, and use the name",
    ),
    (2578, "remove the directive: the line after it has no error"),
    (2583, "use a name the runtime declares: `{0}` is none"),
    (2584, "use a name the runtime declares: `{0}` is none"),
    (
        2585,
        "use a value here: `{0}` is a type, which is gone at run time",
    ),
    (
        2588,
        "declare `{0}` by `let` if it changes, else give the new value a name of its own",
    ),
    (
        2589,
        "write the type out: its definition refers to itself too many times",
    ),
    (
        2590,
        "write a wider type (`string` for a union of texts): this union has too many members",
    ),
    (2591, "use a name the runtime declares: `{0}` is none"),
    (2592, "use a name the runtime declares: `{0}` is none"),
    (2593, "use a name the runtime declares: `{0}` is none"),
    (2595, "write `import {0} from \"package\";`"),
    (
        2610,
        "write `{0}` as an accessor, as `{1}` does, or as a field in both",
    ),
    (
        2611,
        "write `{0}` as a field, as `{1}` does, or as an accessor in both",
    ),
    (
        2612,
        "give `{0}` an initial value here, or remove the declaration: the field of `{1}` is this one, and a new declaration would make it `undefined`",
    ),
    (2613, "write `import { {1} } from \"…\";`"),
    (
        2614,
        "export it by its name from {0}: `export const {1} = …;`, or `export { {1} };`",
    ),
    (
        2615,
        "write the property's type out, or name it with an interface: it is made of itself here",
    ),
    (2628, "assign to a variable: an enum has fixed members"),
    (
        2629,
        "declare a variable of another name to assign to: `{0}` is a class",
    ),
    (
        2630,
        "hold the function in a variable to replace it: `let current = {0};`",
    ),
    (
        2631,
        "assign to a variable or to a member of the namespace that is a `let`",
    ),
    (
        2632,
        "change it in the module that declares it: export a function there that assigns it",
    ),
    (2635, "write the type arguments of one signature"),
    (
        2636,
        "correct the `in` or `out` before the type parameter, or remove it: TypeScript finds the variance itself",
    ),
    (2637, "remove `in` and `out` from the type parameter"),
    (
        2638,
        "test that the value is an object first: `typeof value === \"object\" && value !== null`",
    ),
    (
        2649,
        "write the values in a module of their own, and import them",
    ),
    (2650, "write the members of `{0}` that the class lacks"),
    (
        2651,
        "write the member's value out: a member after it has no value yet",
    ),
    (
        2652,
        "remove the `default`, and export the declaration by its name: `export` before it",
    ),
    (
        2653,
        "write the member in the class: `{1}` declares it without a body",
    ),
    (
        2654,
        "write the members in the class, or declare the class `abstract` too",
    ),
    (
        2655,
        "write the members in the class, or declare the class `abstract` too",
    ),
    (
        2656,
        "write the members in the class, or declare the class `abstract` too",
    ),
    (
        2660,
        "use `super` in a method, an accessor or a constructor of a class with `extends`",
    ),
    (
        2661,
        "declare `{0}` in this module or import it first, then export it",
    ),
    (2662, "read it through the class: `{1}.{0}`"),
    (2663, "read it through the instance: `this.{0}`"),
    (2664, "import the module, or name one the program has"),
    (2665, "declare the types in a module of the package's own"),
    (
        2666,
        "declare in place the names you add, with no `export` statement",
    ),
    (2667, "move the `import` to the top of the file"),
    (2668, "remove the `export`"),
    (
        2669,
        "declare the types in a module of the program's own, and import them",
    ),
    (
        2670,
        "declare the types in a module of the program's own, and import them",
    ),
    (
        2671,
        "declare the type in a module of its own, and import it",
    ),
    (
        2673,
        "call a static method of `{0}` that builds it, or remove `private` from the constructor",
    ),
    (
        2674,
        "call a static method of `{0}` that builds it, or remove `protected` from the constructor",
    ),
    (
        2675,
        "hold an instance in a field instead, or remove `private` from the constructor",
    ),
    (2676, "write every accessor `abstract`, or none"),
    (
        2677,
        "narrow to a part of the parameter's own type, or declare the parameter `unknown`",
    ),
    (
        2678,
        "write a `case` of the type the `switch` tests: this one never matches",
    ),
    (
        2679,
        "declare the function as a class with a constructor, and construct that",
    ),
    (2680, "write `this` as the first parameter"),
    (
        2681,
        "remove the `this` parameter: a constructor makes its own",
    ),
    (2683, "take the object as a parameter: `(object: T) => …`"),
    (2684, "call the method on a value of type `{1}`"),
    (
        2685,
        "call the function on an object of the type of its `this`",
    ),
    (2686, "import it: `import * as {0} from \"package\";`"),
    (
        2687,
        "write the same modifiers (`readonly`, `?`) in every declaration of `{0}`, or rename one",
    ),
    (2689, "write `implements {0}`"),
    (2690, "map the keys: `{ [{1} in {0}]: T }`"),
    (
        2692,
        "write `{0}`: `{1}` is the type of an object that wraps one",
    ),
    (
        2693,
        "use a value here: a type is gone at run time. Import or declare one of another name, or write `value as {0}` for a cast",
    ),
    (2694, "name a type the module exports"),
    (2695, "remove the left side: its value is used by nothing"),
    (
        2696,
        "write the type the value has: `Object` takes any value, and has none of its fields",
    ),
    (
        2697,
        "remove `async`: the function returns its value directly",
    ),
    (
        2698,
        "spread an object: test the value first (`...(value ?? {})`), or name each field",
    ),
    (2699, "rename it: a class has a `{0}` of its own"),
    (
        2700,
        "destructure an object: test the value first, or name each field",
    ),
    (2701, "assign to a variable or a field"),
    (2702, "import the namespace by its name"),
    (
        2703,
        "to forget a variable or a value, assign the variable `undefined`; to remove a field, build an object without it (`const { name, ...rest } = object;`)",
    ),
    (
        2704,
        "build an object without the field (`const { name, ...rest } = object;`)",
    ),
    (2705, "remove `async`: calls return their values directly"),
    (
        2706,
        "write the parameters with a default after those without",
    ),
    (
        2707,
        "write {1} to {2} type arguments between `<` and `>` after the name",
    ),
    (2708, "read a member of the namespace: `{0}.name`"),
    (2709, "name a type of the namespace: `{0}.Name`"),
    (
        2711,
        "import the module at the top: `import { name } from …`",
    ),
    (
        2712,
        "import at the start of the file: `import { name } from \"package\";`",
    ),
    (2713, "write `{0}[\"{1}\"]` for the type of the member"),
    (2714, "give the value a name first, and export the name"),
    (
        2715,
        "write the member in this class: the abstract one has no value in the constructor yet",
    ),
    (
        2716,
        "give the type parameter a default that does not refer to itself",
    ),
    (
        2717,
        "give `{0}` the type `{1}` in this declaration too, or rename one of the two",
    ),
    (2718, "write the property once"),
    (
        2719,
        "rename one of the two types, or declare it once and import it in both places",
    ),
    (
        2720,
        "extend the class, or name an interface: `{1}` has members only its own instances have",
    ),
    (2721, "test the function first: `if (value !== null) { … }`"),
    (
        2722,
        "test the function first: `if (value !== undefined) { … }`",
    ),
    (
        2723,
        "test the function first: `if (value !== null && value !== undefined) { … }`",
    ),
    (2724, "import `{2}`"),
    (
        2729,
        "read the property in the constructor or in a method, or declare it after the one it reads",
    ),
    (
        2730,
        "remove the `this` parameter: an arrow function has the one around it. A function expression takes one",
    ),
    (2731, "convert the symbol first: `String(value)`"),
    (
        2732,
        "keep the data in the program, as an object, or read the file at run time",
    ),
    (
        2734,
        "end the statement before this one with `;`, or write `,` between the two values",
    ),
    (
        2736,
        "give `{0}` a `number`: a `bigint` is converted with `Number(value)`",
    ),
    (
        2739,
        "give every member the type requires, or make those that may be left out optional (`name?: T`)",
    ),
    (
        2740,
        "give every member the type requires, or make those that may be left out optional (`name?: T`)",
    ),
    (
        2741,
        "give `{0}`, or make it optional where it is declared: `{0}?: T`",
    ),
    (
        2743,
        "write as many type arguments as one of the declarations takes, or none",
    ),
    (
        2744,
        "give the parameter a default that refers to those before it alone",
    ),
    (
        2749,
        "write `typeof {0}` for the type of the value, or the name of a type",
    ),
    (
        2754,
        "remove the type arguments: they belong after the parent's name, `extends Parent<T>`",
    ),
    (2763, "give the iterator a `next()` of no required argument"),
    (2764, "give the iterator a `next()` of no required argument"),
    (2765, "give the iterator a `next()` of no required argument"),
    (2766, "delegate to a generator of the same `next` type"),
    (2767, "write `{0}` as a method"),
    (2768, "give the iterator a `next()` method"),
    (2769, "pass the arguments one of the overloads takes"),
    (2774, "call it to test its result"),
    (
        2775,
        "give the assertion function a written type: declare it by `function`, or annotate the `const` that holds it",
    ),
    (
        2776,
        "call the assertion function by its name: hold it in a `const` with a written type",
    ),
    (
        2777,
        "keep the value in a variable or a field, and change it without `?.`",
    ),
    (
        2778,
        "test the object first, and spread into it without `?.`",
    ),
    (
        2779,
        "test the object first (`if (object !== undefined) { object.field = value; }`): `?.` cannot be assigned to",
    ),
    (
        2780,
        "loop with a variable, and assign the field in the body",
    ),
    (
        2781,
        "loop with a variable, and assign the field in the body",
    ),
    (
        2783,
        "remove this `{0}`, or move it after the spread, which sets `{0}` always",
    ),
    (
        2784,
        "remove the `this` parameter: in a class, `this` is the instance",
    ),
    (
        2790,
        "assign it another value (`undefined` where its type takes it: `name: T | undefined`), or build an object without the field (`const { name, ...rest } = object;`)",
    ),
    (
        2793,
        "call it with the arguments of one of its overloads: the implementation's own signature is hidden",
    ),
    (2794, "pass the value"),
    (
        2795,
        "write the type itself: `intrinsic` is the compiler's own",
    ),
    (2796, "write a `,` between the two templates"),
    (2797, "declare the class `abstract` too"),
    (2799, "make the tuple shorter, or write an array: `T[]`"),
    (
        2800,
        "make an array, `T[]`, in place of the tuple, or a shorter one",
    ),
    (2801, "remove the test: the value is always there"),
    (2802, "make an array of it first: `Array.from(value)`"),
    (2803, "assign a field: a private method is fixed"),
    (2804, "rename one of the two private members"),
    (2806, "give the private accessor a getter"),
    (
        2808,
        "write the same modifier before both, or a wider one before the getter",
    ),
    (
        2809,
        "write parentheses around the whole assignment, `({ name } = value);`, or `const` before the pattern",
    ),
    (2812, "read a member the type declares"),
    (
        2813,
        "declare one signature with a union or optional parameters",
    ),
    (
        2814,
        "rename one of the two: a class and a function are two values",
    ),
    (
        2815,
        "take the arguments by a rest parameter: `(...items: T[]) => …`",
    ),
    (2816, "read the class by its name: `Name.member`"),
    (2819, "rename the namespace: `{0}` is reserved"),
    (2820, "write `{2}`"),
    (2833, "write `{1}`"),
    (2838, "write the same constraint in every `infer {0}`"),
    (
        2839,
        "compare what the two objects hold (`a.id === b.id`), or keep one in a variable: a new object equals no other",
    ),
    (
        2840,
        "extend an object type: `string` and its like are none",
    ),
    (
        2842,
        "name the type of the parameter after the pattern: `({ a }: { a: string })`",
    ),
    (
        2844,
        "rename the parameter of the constructor, or declare the field's type without it",
    ),
    (
        2845,
        "test with `Number.isNaN(value)`: `NaN` equals no value, itself included",
    ),
    (2846, "write `import type { Name } from \"./module\";`"),
    (
        2848,
        "test the class itself, without type arguments: `value instanceof Name`",
    ),
    (2850, "declare it with `const`, and close it in a `finally`"),
    (2851, "declare it with `const`, and close it in a `finally`"),
    (
        2852,
        "declare it with `const`, and close it in a `finally { … }`",
    ),
    (
        2853,
        "declare it with `const`, and close it in a `finally { … }`",
    ),
    (
        2855,
        "read it by `this.{0}`: a field is the instance's, not the parent class's",
    ),
    (2858, "write the value as a text: `with { type: \"json\" }`"),
    (
        2859,
        "write the types out in fewer steps, or cast the value (`value as T`)",
    ),
    (2860, "write a class after `instanceof`"),
    (
        2861,
        "write a class whose `[Symbol.hasInstance]` returns a `boolean`",
    ),
    (
        2862,
        "write through a type that is known here: take the object as `Record<K, V>`, or the value as `T[K]`",
    ),
    (2863, "extend a class: `{0}` is a primitive"),
    (2864, "implement an interface: `{0}` is a primitive"),
    (2865, "import it by `import type`, or rename one of the two"),
    (2866, "rename the import, or the global of its name"),
    (2868, "use a name the runtime declares: `{0}` is none"),
    (
        2869,
        "remove the `??` and its right side: the left one always has a value",
    ),
    (
        2870,
        "remove the right side of the `??`: the left one always has a value",
    ),
    (2871, "remove the left side: it never has a value"),
    (
        2872,
        "test a value that can be false: this one never is, so the other branch never runs",
    ),
    (
        2873,
        "test a value that can be true: this one never is, so the branch never runs",
    ),
    (2880, "write `with` in place of `assert`"),
    (
        2881,
        "remove the `??` and its right side: the left one always has a value",
    ),
    (2882, "import a module the program has"),
    (
        4104,
        "copy the value: `[...value]`, or take a `readonly` array where it is not changed",
    ),
    (
        4105,
        "read it on a value of the class itself, in a method of the class, or make the member public",
    ),
    (
        4109,
        "write the type without itself among its own type arguments: name it in an `interface`",
    ),
    (
        4110,
        "write the type without itself among its own elements: name it in an `interface`",
    ),
    (4111, "read it by its key: `object[\"{0}\"]`"),
    (4112, "remove `override`: the class has no parent"),
    (4113, "remove `override`, or name a member of `{0}`"),
    (4114, "write `override` before the member"),
    (4115, "write `override` before the parameter"),
    (4116, "write `override` before the member"),
    (4117, "write `{1}`, or remove `override`"),
    (
        4127,
        "remove `override`, or name the member by a word: a name that is computed overrides nothing for certain",
    ),
    (
        5076,
        "write parentheses around one of them: `(a || b) ?? c` or `a || (b ?? c)`",
    ),
    (5085, "write one `...` or `?` for the element"),
    (5086, "write the `?` after the name: `name?: T`"),
    (5087, "write the `...` before the name: `...name: T[]`"),
    (
        5097,
        "remove the extension: `import { name } from \"./module\";`",
    ),
    (
        5114,
        "write the type without itself among its own type arguments: name it in an `interface`",
    ),
    (
        5115,
        "name one of the types with an interface that lists its members, so that it does not grow at each step",
    ),
    (6053, "remove the reference to the file"),
    (6054, "give the compiler a file of TypeScript, `name.ts`"),
    (6137, "import a module the program has"),
    (6188, "write `_` between two digits alone: `1_000`"),
    (6189, "write one `_` between two digits: `1_000`"),
    (6234, "remove the `()`: the getter is read as a field"),
    (
        6263,
        "import a module of TypeScript, and read another file at run time: `readText(path)` of `submilli:fs`",
    ),
    (
        6504,
        "write the file in TypeScript, `name.ts`, with a type for each parameter",
    ),
    (
        6807,
        "write the shift as `{0} {1} {2}`: only the last five bits of the count are read",
    ),
    (7005, "write its type: `{0}: T`"),
    (
        7006,
        "write its type: `{0}: T`. A default value gives it one too: `{0} = value`",
    ),
    (7008, "write its type: `{0}: T`"),
    (7009, "write a class to construct with `new`"),
    (
        7010,
        "write the type it returns: `{0}(…): T`, `void` where it returns nothing",
    ),
    (7011, "write the type it returns: `(…): T => …`"),
    (7012, "write the type it returns: `(…): T => …`"),
    (7013, "write the type it constructs: `new (…): T`"),
    (7014, "write the type it returns: `(…) => T`"),
    (7015, "index by a `number`"),
    (
        7016,
        "import a package of the runtime or a module of the program: a package of JavaScript declares no types here",
    ),
    (7017, "declare an index signature: `[key: string]: T`"),
    (7018, "write its type: `{0}: T`"),
    (7019, "write the type of an array: `...{0}: T[]`"),
    (
        7020,
        "write the type it returns: `(…): T`, `void` where it returns nothing",
    ),
    (
        7022,
        "write its type: `const {0}: T = …`, as its value refers to itself",
    ),
    (
        7023,
        "write the type it returns: `{0}(…): T`, as its body refers to itself",
    ),
    (
        7024,
        "write the type the function returns: its body refers to itself",
    ),
    (7025, "write what the generator gives: `Generator<T>`"),
    (
        7027,
        "remove the code, or the `return`, `throw`, `break` or endless loop before it",
    ),
    (
        7028,
        "remove the label, or name it in a `break` or a `continue`",
    ),
    (
        7029,
        "add `break;` at the end of the case body, or `return …;`",
    ),
    (7030, "return a value on every path"),
    (
        7031,
        "write the type of the whole pattern after it: `{ {0} }: { {0}: T }`",
    ),
    (
        7032,
        "write the type of the setter's parameter: `set {0}(value: T)`",
    ),
    (7033, "write the type the getter returns: `get {0}(): T`"),
    (7034, "write its type: `let {0}: T`"),
    (
        7036,
        "write the module's name as a text, in an import at the top of the file",
    ),
    (7039, "write the type of the values: `{ [K in Keys]: T }`"),
    (7041, "take the object as a parameter: `(object: T) => …`"),
    (
        7042,
        "read the file at run time: `JSON.parse(readText(path))`, with `readText` of `submilli:fs`",
    ),
    (7051, "write the name and the type: `{0}: {1}`"),
    (7052, "call the method: `{1}(key)`"),
    (
        7053,
        "declare an index signature (`[key: string]: T`), or read a member by its name",
    ),
    (
        7054,
        "index it by one of its keys, or declare a type that takes the key: `Record<K, V>`",
    ),
    (7055, "write the type it yields: `Generator<T>`"),
    (
        7057,
        "write the type of the `yield`: `const value: T = yield …`",
    ),
    (7059, "write `value as T`"),
    (
        7060,
        "write a comma after the type parameter: `<T,>(value: T) => value`",
    ),
    (
        7061,
        "write the other members in a type of their own, and join the two in an `interface`",
    ),
    (
        8020,
        "write the type as TypeScript does: `T | null` for `?T`, `T` for `!T`, `unknown` for `*` and `T[]` for `...T`",
    ),
    (
        17_005,
        "remove the `super(…)`: the class has no parent's constructor to call",
    ),
    (
        17006,
        "write the parentheses the program means: `({0}value) ** power` or `{0}(value ** power)`",
    ),
    (
        17007,
        "write parentheses around the assertion: `(value as T) ** power`",
    ),
    (
        17009,
        "call `super(…)` before the first use of `this`: the parent's constructor makes the object",
    ),
    (
        17011,
        "call `super(…)` before the first use of `super.name`: the parent's constructor makes the object",
    ),
    (17012, "write `{1}.{2}`"),
    (17013, "read `{0}` in a function or a constructor alone"),
    (17019, "write `{1}`"),
    (17020, "write `{1}`"),
    (17021, "write the word without `\\u` escapes"),
    (
        18004,
        "declare `{0}` first, or write its value: `{0}: value`",
    ),
    (
        18006,
        "write the constructor as a method: `constructor(…) { … }`",
    ),
    (
        18009,
        "rename the parameter without the `#`: only a member of a class has one",
    ),
    (
        18010,
        "remove the modifier: a `#` name is private by itself",
    ),
    (
        18011,
        "assign it `undefined`: a private field cannot be deleted",
    ),
    (18012, "rename it: `{0}` is reserved"),
    (
        18013,
        "read it in a method of the class: a `#` name is private to it",
    ),
    (18014, "rename one of the two private members"),
    (
        18016,
        "write a `#` name in the body of its class alone; a comment starts with `//`",
    ),
    (18019, "remove `{0}` from the private name"),
    (18024, "write the enum's member without `#`"),
    (
        18026,
        "move the `#!` line to the start of the file, or remove it",
    ),
    (18029, "take the parameter by a name without `#`"),
    (
        18030,
        "read a private name without `?.`: test the object first",
    ),
    (
        18031,
        "write the types of the member alike in every part of the intersection",
    ),
    (18033, "give the member a number or a string"),
    (
        18036,
        "remove the decorator, or name the class before it is used",
    ),
    (
        18_037,
        "remove `await`: calls return their values directly here",
    ),
    (
        18_038,
        "loop with `for (const item of items)`: calls return their values directly here",
    ),
    (
        18_041,
        "end the block with an `if` around the rest, or move it to a static method and call that",
    ),
    (
        18046,
        "narrow it first: `typeof {0} === \"string\"`, `Array.isArray({0})`, or a test of its fields",
    ),
    (18047, "test it first: `if ({0} !== null) { … }`"),
    (18048, "test it first: `if ({0} !== undefined) { … }`"),
    (
        18049,
        "test it first: `if ({0} !== null && {0} !== undefined) { … }`",
    ),
    (
        18050,
        "use a value that is there: remove `{0}`, or test for it with `=== {0}`",
    ),
    (
        18_054,
        "declare it by `const`, and release it in a `finally`",
    ),
    (
        18055,
        "write the text itself, or the name of a member before",
    ),
    (18056, "give the member a value: `Name = 1`"),
    (
        18058,
        "import the module as a whole: `import defer * as name from \"package\";`, or without `defer`",
    ),
    (
        18059,
        "import the module as a whole: `import defer * as name from \"package\";`, or without `defer`",
    ),
    (
        18_061,
        "write `import { name } from \"package\";` at the top of the file: `import.{0}` is nothing",
    ),
    (
        18_064,
        "read the field by its name: `const value = object.#name;`",
    ),
    (
        18111,
        "name what is imported: `import source name from \"package\";`, or without `source`",
    ),
    (18_112, "import by one name: `import source name from …;`"),
    (18114, "write a `.` for the `?.`"),
    (
        18117,
        "import the module as a whole: `import defer * as name from \"package\";`, or without `defer`",
    ),
];

/// The note of an error of `code` with the message arguments `args`.
pub(in crate::hints) fn note(code: i32, args: &[String]) -> Option<String> {
    let found = NOTES.binary_search_by_key(&code, |(code, _)| *code).ok()?;
    let (_, template) = NOTES.get(found)?;
    let mut text = String::with_capacity(template.len());
    let mut rest = *template;
    while let Some(at) = rest.find('{') {
        let (before, from) = rest.split_at_checked(at)?;
        text.push_str(before);
        let argument = ["{0}", "{1}", "{2}", "{3}"]
            .iter()
            .position(|hole| from.starts_with(hole));
        let skipped = match argument {
            Some(index) => {
                let argument = args.get(index).map_or("", String::as_str);
                if argument.is_empty()
                    || argument.len() > REPEATED
                    || argument.contains('\n')
                    || argument.contains(RESERVED_PREFIX)
                    || argument.contains(LIBRARY_DIRECTORY)
                {
                    text.push('…');
                } else {
                    let argument = crate::sources::text_of(argument);
                    // (A type that holds a backtick takes a longer fence.)
                    if argument.contains('`')
                        && text.ends_with('`')
                        && from.get("{0}".len()..)?.starts_with('`')
                    {
                        text.pop();
                        text.push_str(&crate::quoting::code(argument));
                        rest = from.get("{0}`".len()..)?;
                        continue;
                    }
                    text.push_str(&argument);
                }
                "{0}".len()
            }
            None => {
                text.push('{');
                1
            }
        };
        rest = from.get(skipped..)?;
    }
    text.push_str(rest);
    Some(text)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::{NOTES, note};

    #[test]
    fn the_notes_are_sorted_by_code_with_one_each() {
        for pair in NOTES.windows(2) {
            assert!(pair[0].0 < pair[1].0, "{} then {}", pair[0].0, pair[1].0);
        }
    }

    #[test]
    fn a_note_repeats_the_arguments_that_are_short() {
        let args = ["x".to_string()];
        assert_eq!(
            note(2588, &args).unwrap(),
            "declare `x` by `let` if it changes, else give the new value a name of its own"
        );
        // A long one, one of several lines and a missing one are elided.
        for argument in ["y".repeat(81), "a\nb".to_string(), String::new()] {
            assert_eq!(note(2689, &[argument]).unwrap(), "write `implements …`");
        }
        assert_eq!(note(2689, &[]).unwrap(), "write `implements …`");
        // A brace that is no argument is text.
        assert_eq!(
            note(7031, &["a".to_string()]).unwrap(),
            "write the type of the whole pattern after it: `{ a }: { a: T }`"
        );
        assert_eq!(note(1, &[]), None);
    }
}
