// throws: ReferenceError
// A closure that reads a `let` of the top level, called before the `let`'s
// declaration has run (the operator's O-119).
const read = (): number => late;
const first = read();
let late = 1;
function main(): number {
  return first;
}
