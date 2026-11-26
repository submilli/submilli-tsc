// result: 0
// Operators on an element by a key of a type parameter (INT-080, I-364):
// TypeScript reads the operand through its base constraint (`number`,
// `bigint`, `string`), and a compound assignment writes the result back;
// narrowed (`I[K] & {}`) and in a loop's test.
class S {
  x = 1;
  n = 2n;
  s = "a";
  add<K extends "x">(k: K): number { return this[k] + 10; }
  inc<K extends "x">(k: K): number { this[k] += 5; return this.x; }
  pre<K extends "x">(k: K): number { return ++this[k]; }
  post<K extends "x">(k: K): number { this[k]++; return this.x; }
  big<K extends "n">(k: K): bigint { return this[k] * 3n; }
  cmp<K extends "x">(k: K): boolean { return this[k] < 100; }
  neg<K extends "x">(k: K): number { return -this[k]; }
  cat<K extends "s">(k: K): string { this[k] += "b"; return this[k] + "!"; }
  eq<K extends "x">(k: K): boolean { return this[k] === 8; }
  tpl<K extends "x">(k: K): string { return `${this[k]}`; }
}
interface I { x: number; s: string }
function f<K extends "x">(i: I, k: K): number { return i[k] * 2; }
function g<K extends "s">(i: I, k: K): string { return i[k] + "!"; }
function h<T extends { x: number }, K extends "x">(t: T, k: K): number { return t[k] - 1; }
interface N { o?: number; u: string | number }
function narrowed<K extends "o">(i: N, k: K): number { const v = i[k]; if (v !== undefined) { return v + 1; } return 0; }
function typed<K extends "u">(i: N, k: K): number { const v = i[k]; if (typeof v === "string") { return v.length; } return v; }
class W {
  x = 1;
  loop<K extends "x">(k: K): number { let r = 0; while (this[k] < 5) { this[k] += 1; r++; } return r; }
}
function main(): number {
  const s = new S();
  if (s.add("x") !== 11) return 1;
  if (s.inc("x") !== 6) return 2;
  if (s.pre("x") !== 7) return 3;
  if (s.post("x") !== 8) return 4;
  if (s.big("n") !== 6n) return 5;
  if (!s.cmp("x")) return 6;
  if (s.neg("x") !== -8) return 7;
  if (s.cat("s") !== "ab!") return 8;
  if (!s.eq("x")) return 9;
  if (s.tpl("x") !== "8") return 10;
  if (f({ x: 4, s: "a" }, "x") !== 8) return 11;
  if (g({ x: 4, s: "a" }, "s") !== "a!") return 12;
  if (h({ x: 4 }, "x") !== 3) return 13;
  if (narrowed({ o: 2, u: 1 }, "o") !== 3) return 14;
  if (typed({ u: "ab" }, "u") !== 2 || typed({ u: 5 }, "u") !== 5) return 15;
  if (new W().loop("x") !== 4) return 16;
  return 0;
}
