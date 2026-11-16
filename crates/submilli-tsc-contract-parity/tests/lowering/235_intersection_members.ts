// result: 0
// Members of intersections (INT-030): a member two interfaces declare is
// read by name from the object both describe (a branded string's member,
// the string's own, waits for a cast to make one: INT-023).
interface A {
  n: number;
  a: string;
}
interface B {
  n: number;
  b: string;
}
function total(x: A & B): number {
  return x.n + x.a.length + x.b.length;
}
function main(): number {
  if (total({ n: 1, a: "xy", b: "z" }) !== 4) return 1;
  return 0;
}
