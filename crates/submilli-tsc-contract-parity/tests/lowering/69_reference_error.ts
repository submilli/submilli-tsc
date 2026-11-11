// throws: ReferenceError
// A top-level function that reads a later let before the let's declaration
// has run (TypeScript accepts it; the run throws, as in JavaScript).
function early(): number {
  return late;
}
const first = early();
let late = 1;
function main(): number {
  return first;
}
