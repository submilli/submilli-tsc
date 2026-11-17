// throws: ReferenceError
// A compound assignment whose receiver is a global `let` read before its
// declaration runs (INT-034): JavaScript's read of the receiver throws
// `ReferenceError`, before anything is written.
type O = { p: number };
function bump(): number { return o.p += 1; }
const early = bump();
let o: O = { p: 1 };
function main(): number { return early; }
