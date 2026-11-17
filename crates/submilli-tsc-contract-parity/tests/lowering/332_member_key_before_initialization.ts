// throws: ReferenceError
// An update whose key is a global `let` read before its declaration runs
// (INT-034): JavaScript evaluates the receiver, then the key, whose read
// throws `ReferenceError`.
const xs = [1, 2];
function bump(): number { return xs[i]++; }
const early = bump();
let i = 0;
function main(): number { return early; }
