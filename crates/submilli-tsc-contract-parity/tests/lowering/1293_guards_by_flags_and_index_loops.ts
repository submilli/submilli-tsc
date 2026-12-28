// result: 00000000010100000,00000000010100000,00011000000000000,00011000000000000,00011000000000000,00010000000000100,00011000000000000,00010001000000000,00011000000000000,00011000000000000,PQr/1Za1.03-nullGIVENI?sns.7
// Written guards by a flag, by two `if`s one after another, by a loop over an
// index and in a `try` (row `user-predicates`, O-43; D-1358 to D-1364, I-900,
// I-1644, I-1645): what each says of each sample is what the sample is, and a
// read narrowed by it runs.
type U = { k: "a"; x: number } | { k: "b"; y: string };
type E = { a: string; b: number };
type A = { kind: "a"; id: string | null };
type B = { kind: "b"; id: string | null };

function text(v: unknown): v is string { return typeof v === "string"; }

function twoIfs(v: unknown): v is U {
  if (typeof v !== "object" || v === null || !("k" in v)) return false;
  const o = v as Record<string, unknown>;
  const k = o.k;
  if (k !== "a" && k !== "b") return false;
  if (k === "a") { if (typeof o.x !== "number") return false; }
  if (k === "b") { if (typeof o.y !== "string") return false; }
  return true;
}
function byOrs(v: unknown): v is U {
  if (typeof v !== "object" || v === null || !("k" in v)) return false;
  if (v.k !== "a" && v.k !== "b") return false;
  return (v.k !== "a" || ("x" in v && typeof v.x === "number")) && (v.k !== "b" || ("y" in v && typeof v.y === "string"));
}
function flag(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { if (typeof e !== "string") ok = false; }
  return ok;
}
function wrong(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let bad = false;
  for (const e of v) { if (!text(e)) { bad = true; break; } }
  return !bad;
}
function joined(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { ok = ok && text(e); }
  return ok;
}
function elements(v: unknown): v is E[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) {
    if (typeof e !== "object" || e === null || !("a" in e)) return false;
    const o = e as Record<string, unknown>;
    if (typeof o.a !== "string") ok = false;
    ok &&= typeof o.b === "number";
  }
  return ok;
}
function byIndex(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = 0; i < v.length; i++) { if (typeof v[i] !== "string") return false; }
  return true;
}
function byIndexNamed(v: unknown): v is string[][] {
  if (!Array.isArray(v)) return false;
  for (let i = 0; i < v.length; i += 1) {
    const r: unknown = v[i];
    if (!Array.isArray(r)) return false;
    for (let j = 0; j < r.length; ++j) { if (typeof r[j] !== "string") return false; }
  }
  return true;
}
function everyIndex(v: unknown): v is string[] {
  return Array.isArray(v) && v.every((_, i) => typeof v[i] === "string");
}
function tried(v: unknown): v is string[] {
  try { return Array.isArray(v) && v.every(text); } catch { return false; }
}
function member(v: { x: number | null }, o: { x: number | null }): v is { x: number } {
  const c = v.x !== null;
  if (!c) { o.x = null; }
  return c;
}
function given(v: { a: unknown }): v is { a: string } {
  const ok = typeof v.a === "string";
  if (!ok) return false;
  v.a = "given";
  return true;
}
function known(v: A | B): v is (A | B) & { id: string } { return typeof v.id === "string"; }
function noted(v: unknown[]): string {
  let ok = true;
  for (const x of v) { ok = ok && v.some((e) => text(e)); }
  return ok ? "s" : "n";
}

abstract class Nd { abstract isLf(): this is Lf; }
class Br extends Nd { isLf(): this is Lf { return false; } }
class Lf extends Nd { v = 7; isLf(): this is Lf { return true; } }

const samples: unknown[] = [
  "s", null, {}, [], ["p", "q"], ["p", 1], [null], [["r"], []], [["r"], [2]],
  { k: "a", x: 1 }, { k: "a", x: "1" }, { k: "b", y: "z" }, { k: "b", x: 1 }, { k: "c", x: 1, y: "z" },
  [{ a: "a", b: 1 }], [{ a: "a", b: "1" }], [{ a: 1, b: 1 }, { a: "a", b: 1 }],
];
function marks(is: (v: unknown) => boolean): string {
  return samples.map((v) => (is(v) ? "1" : "0")).join("");
}
function reads(): string {
  let out = "";
  for (const v of samples) {
    if (twoIfs(v)) out += v.k === "a" ? v.x.toFixed(0) : v.y.toUpperCase();
    if (flag(v)) out += v.join("").toUpperCase();
    if (byIndexNamed(v)) out += v.map((r) => r.join("+")).join("/");
    if (elements(v)) out += v.map((e) => e.a + e.b.toFixed(1)).join("");
  }
  const one: { x: number | null } = { x: 3 };
  const none: { x: number | null } = { x: null };
  out += member(one, none) ? one.x.toFixed(0) : "-";
  out += member(none, one) ? none.x.toFixed(0) : "-";
  out += one.x === null ? "null" : "kept";
  const held: { a: unknown } = { a: "h" };
  out += given(held) ? held.a.toUpperCase() : "-";
  const both: (A | B)[] = [{ kind: "a", id: "i" }, { kind: "b", id: null }];
  for (const v of both) out += known(v) ? v.id.toUpperCase() : "?";
  out += noted(["t", 1]) + noted([1]) + noted([]);
  const all: Nd[] = [new Br(), new Lf()];
  for (const n of all) out += n.isLf() ? n.v.toFixed(0) : ".";
  return out;
}

function main(): string {
  return [
    marks((v) => twoIfs(v)), marks((v) => byOrs(v)), marks((v) => flag(v)), marks((v) => wrong(v)),
    marks((v) => joined(v)), marks((v) => elements(v)), marks((v) => byIndex(v)), marks((v) => byIndexNamed(v)),
    marks((v) => everyIndex(v)), marks((v) => tried(v)), reads(),
  ].join(",");
}
