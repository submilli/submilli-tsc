// throws: TypeError
// A member every value has written on a string held at a union: JavaScript
// (a module, in strict mode) throws a `TypeError` (INT-030, review round
// 11).
function custom(): string { return "custom"; }
// (PRF-021, D-935) union-member-write: the write is made on each member,
// narrowed by `typeof`.
function w(x: string | { a: number }): number { if (typeof x === "string") x.toString = custom; else x.toString = custom; return 0; }
function main(): number { return w("abc"); }
