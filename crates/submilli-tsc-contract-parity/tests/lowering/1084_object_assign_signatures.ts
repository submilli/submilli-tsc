// result: 1 1strue 4 true 2|1y|12 10|{"x":2}|1 true
// `Object.assign` by TypeScript's signatures, an intersection of up to four
// objects, and `Set#intersection`, whose result holds what both hold
// (INT-160, SUB-2694; rows `array-api`, `collections-api`).
interface O { a: number; b?: string }
class P { x = 1; y = 2; sum(): number { return this.x + this.y; } }
function objects(): string {
  const m = Object.assign({}, { x: 1 });
  const p = Object.assign({ a: 1 }, { b: "s" }, { c: true });
  const q = Object.assign({ a: 1 }, { b: "s" }, { c: true }, { d: 4 });
  const t = { k: 1 };
  const r = Object.assign(t, { z: 2 });
  return `${m.x} ${p.a}${p.b}${p.c} ${q.d} ${r === t} ${r.z}`;
}
function written(): string {
  const d: O = { a: 1, b: "x" };
  const u: Partial<O> = { b: "y" };
  const m: O = Object.assign({}, d, u);
  return `${m.a}${m.b}`;
}
function instance(): string {
  const p = Object.assign(new P(), { x: 10 });
  return `${p.sum()} ${p.x}`;
}
function spread(): string {
  const parts: { x: number }[] = [{ x: 1 }, { x: 2 }];
  return JSON.stringify(Object.assign({ x: 0 }, ...parts));
}
function both(): string {
  const s: Set<number | string> = new Set<number | string>([1, "a", 2]);
  const n: Set<number> = s.intersection(new Set([1, 3]));
  return `${n.size} ${n.has(1)}`;
}
function main(): string { return [objects(), written(), instance(), spread(), both()].join("|"); }
