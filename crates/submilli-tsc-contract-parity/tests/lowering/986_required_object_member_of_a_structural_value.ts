// result: 0
// INT-142's review, round 1: a required member every object inherits from
// `Object.prototype` (`toString(): string`), which an object literal does
// not write: TypeScript relates `{ n: 1 }` to the type (the prelude
// `Object`'s member counts, I-675, D-784), and JavaScript calls the
// inherited member. Each failing check prints its number.
type S = { n: number; toString(): string };
function str(x: S): string { return x.toString(); }
function main(): number {
  let failures = 0;
  let got = "";
  try { got = str({ n: 1 }); } catch (e) { got = "threw"; }
  if (got !== "[object Object]") { console.log(1); failures++; }
  return failures;
}
