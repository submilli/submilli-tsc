// result: 0
// Logical assignments of properties and elements (INT-034): JavaScript
// evaluates the right operand and writes it only where the operator
// takes it (`??=` of a nullish read, `||=` of a falsy one, `&&=` of a
// truthy one); the value is the operator's.
type O = { a?: number; b: boolean; c: string; d: number | null };
let calls = 0;
function count(v: number): number { calls += 1; return v; }
function called(): number { return calls; }
function main(): number {
  const o: O = { b: false, c: "x", d: null };
  o.a ??= count(1);
  o.a ??= count(2);
  if (o.a !== 1 || called() !== 1) return 1;
  o.b ||= true;
  o.b ||= count(1) > 100;
  if (o.b !== true || called() !== 1) return 2;
  o.c &&= "y";
  if (o.c !== "y") return 3;
  const v = (o.d ??= count(3));
  if (v !== 3 || o.d !== 3 || called() !== 2) return 4;
  const xs = [0, 2];
  xs[0] ||= count(9);
  xs[1] ||= count(10);
  xs[1] &&= count(11);
  if (xs.join() !== "9,11" || called() !== 4) return 5;
  const w = (xs[0] &&= 0);
  if (w !== 0 || xs[0] !== 0) return 6;
  return 0;
}
