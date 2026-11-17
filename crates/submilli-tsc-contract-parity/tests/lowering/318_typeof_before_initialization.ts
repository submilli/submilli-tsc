// throws: ReferenceError
// `typeof x` of a global `let` before its declaration runs (INT-020): the
// operand is read, which throws `ReferenceError` (unlike an undeclared
// name, which TypeScript rejects).
function tag(): string { return typeof g; }
const early = tag();
let g = 1;
function main(): string { return early; }
