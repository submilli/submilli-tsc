// result: 11
// A write by name of a value of a union of a class's instance and an array
// writes the member of whichever value it is. Upstream defect, row
// `class-union-pattern` (I-368): the back end's codegen of the write by name
// emits a message no analysis pass interned.
class L { length = 0; }
function g(u: L | number[]): number { u.length = 1; return u.length; }
function main(): number { return g([1, 2, 3]) * 10 + g(new L()); }
