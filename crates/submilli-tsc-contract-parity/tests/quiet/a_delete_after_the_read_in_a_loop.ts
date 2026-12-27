// result: 14
// A `delete` of `o.v` in parentheses after its read in a loop that starts
// after the test: it reaches the read through the loop's back edge, where
// TypeScript keeps the narrowing to `number`, so the `??` on the second
// iteration's read is left out of the type (INT-035's review, round 1).
// (Row `delete-element-narrowing` of docs/divergences.md §7: since PRF-034 both
// operands are kept and the property is read again, as in JavaScript.)
interface Box {
  v?: number;
}
function f(o: Box): number {
  let s = 0;
  let n = 0;
  if (o.v !== undefined) {
    while (n < 2) {
      s = s + (o.v ?? 9);
      delete (o.v);
      n = n + 1;
    }
  }
  return s;
}
function main(): number {
  return f({ v: 5 });
}
