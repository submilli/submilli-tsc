// throws: TypeError
// A call between a check and a read assigns the variable `null`
// (INT-006, row `narrowing-across-calls`): TypeScript still reads a
// string there, and the member read fails, as in JavaScript.
let x: string | null = "abc";
function clear(): void {
  x = null;
}
function main(): number {
  if (x !== null) {
    clear();
    return x.length;
  }
  return -1;
}
