// throws: TypeError
// A member every value has written on a string held at a union: JavaScript
// (a module, in strict mode) throws a `TypeError` (INT-030, review round
// 11).
function custom(): string { return "custom"; }
function w(x: string | { a: number }): number { x.toString = custom; return 0; }
function main(): number { return w("abc"); }
