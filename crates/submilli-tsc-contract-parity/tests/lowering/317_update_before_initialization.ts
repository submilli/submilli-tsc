// throws: ReferenceError
// An update of a global `let` before its declaration runs (INT-020):
// JavaScript's read of the binding throws `ReferenceError`.
function bump(): number { return g++; }
const early = bump();
let g = 1;
function main(): number { return early; }
