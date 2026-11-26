// result: 11
// A write by name of a value of a union of a class's instance and an array
// writes the member of whichever value it is. Row `class-union-pattern`:
// until `a9c910fb` the back end's codegen of the write by name emitted a
// message no analysis pass interned (SUB-2500, fixed there, INT-070).
class L { length = 0; }
function g(u: L | number[]): number { u.length = 1; return u.length; }
function main(): number { return g([1, 2, 3]) * 10 + g(new L()); }
