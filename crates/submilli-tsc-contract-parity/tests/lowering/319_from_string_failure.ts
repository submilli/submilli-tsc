// throws: SyntaxError
// `BigInt.fromString` of a text that is no integer (INT-020) throws, as
// JavaScript's `BigInt("1.5")` throws `SyntaxError`.
function main(): bigint { return BigInt.fromString("1.5"); }
