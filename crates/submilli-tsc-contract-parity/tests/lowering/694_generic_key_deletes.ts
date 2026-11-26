// result: 0
// `delete` by a key of a type parameter or of a union of names, each an
// optional property (INT-080, I-365, O-77): JavaScript evaluates the
// receiver, then the key, and removes the property of the key's name.
class P { a?: number = 1; b?: string = "s"; c = 3; }
interface O { a?: number; b?: string }
function d<K extends "a">(p: P, k: K): boolean { return delete p[k]; }
function d2<K extends "a" | "b">(p: P, k: K): boolean { return delete p[k]; }
function d3(o: O, k: "a" | "b"): boolean { return delete o[k]; }
function d4<K extends "b">(o: O, k: K): boolean { const r = delete o[k]; return r; }
let log = "";
function logged(): string { return log; }
function key<K extends "a" | "b">(k: K): K { log += k; return k; }
function recv(p: P): P { log += "r"; return p; }
function main(): number {
  const p = new P();
  if (!d(p, "a")) return 1;
  if (p.a !== undefined || "a" in p) return 2;
  const q = new P();
  if (!d2(q, "b")) return 3;
  if ("b" in q || !("a" in q)) return 4;
  const o: O = { a: 1, b: "x" };
  if (!d3(o, "a") || "a" in o || !("b" in o)) return 5;
  if (!d4(o, "b") || "b" in o) return 6;
  const r = new P();
  delete recv(r)[key("a")];
  if (logged() !== "ra" || "a" in r || r.c !== 3) return 7;
  return 0;
}
