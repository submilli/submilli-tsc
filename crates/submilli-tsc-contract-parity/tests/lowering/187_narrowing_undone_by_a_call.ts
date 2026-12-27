// result: 3
// A call between a check and a read assigns the variable `null` (INT-006,
// row `narrowing-across-calls`). The script narrows a `const` read of the
// variable, which keeps the string the check saw, as in JavaScript
// (scripts 1088 on read the variable itself).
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
