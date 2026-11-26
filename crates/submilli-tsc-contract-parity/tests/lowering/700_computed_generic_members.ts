// result: 0
// A computed member of a literal of a key of one literal type whose value
// is generic, at a plain member of the contextual type (INT-080, I-263):
// JavaScript holds the function at the key's name; the value converted at
// that member.
const k = "z";
const n = 1;
function id<T>(x: T): T { return x; }
function main(): number {
  const o: { z(x: number): number } = { [k]<T>(x: T): T { return x; } };
  const p: { z(x: number): number } = { [k]: function <T>(x: T): T { return x; } };
  const q: { z: (x: number) => number; 1: (s: string) => string } = { [k]: id, [n]: id };
  const r: { z(x: number): number; w: number } = { w: 2, [k]<T>(x: T): T { return x; } };
  if (q[1]("a") !== "a") return 1;
  if (o.z(3) + p.z(4) + q.z(5) + r.z(1) + r.w !== 15) return 2;
  return 0;
}
