// result: 3
// A call between a check and a read assigns the variable `null`
// (INT-006, row `narrowing-across-calls`). Since PRF-005 (rows
// `narrowing-across-calls`, O-127, and `narrowing-across-own-calls`,
// O-132) the read of `x` after the call has the declared type, so the
// script narrows a `const` read of the variable instead: the `const`
// keeps the string the check saw, as in JavaScript.
let x: string | null = "abc";
function clear(): void {
  x = null;
}
function main(): number {
  const value = x;
  if (value !== null) {
    clear();
    return value.length;
  }
  return -1;
}
