// throws: ReferenceError
// A key that is a name is a read: the element `o[K]` of an object type
// read before the constant `K` is initialized throws JavaScript's
// `ReferenceError`, after the receiver and before the member (INT-030,
// fix check of round 13).
interface I { a: number }
function g(o: { a: number }, i: I): number { return o[K] + i[K]; }
const r = g({ a: 1 }, { a: 2 });
const K = "a";
function main(): number { return r; }
