// throws: TypeError
// A member every value has written on a string held at a union: JavaScript
// (a module, in strict mode) throws a `TypeError` (INT-030, review round
// 11).
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
function custom(): string { return "custom"; }
// (PRF-021, D-935) union-member-write: the write is made on each member,
// narrowed by `typeof`.
// (PRF-024, D-949) method-slot-write: an assignment of the primitive's
// method is rejected since; a view of it as a field of a function type
// (row `primitive-object-view`, D-234) is written instead, which
// JavaScript refuses alike.
function w(x: string | { a: number }): number { if (typeof x === "string") { const v: { toString: () => string } = x; v.toString = custom; } else Object.assign(x, { toString: custom } as object); return 0; }
function main(): number { return w("abc"); }
