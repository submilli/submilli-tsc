// result: 00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00011000000000,00010000100000,00000000000100,0PQPQ2r/a1.0-XYSET;no a.no a.no a.no a.no a.no a.no a.no a.no a.no a.no a.b.a.b.wrong.wrong
// Written guards by loops of other forms than `for`-`of` and `for` upwards, by
// names that a `forEach` assigns, by a count and a list of what is wrong, by
// what a `filter` left and by names of members (row `user-predicates`, O-43;
// D-1438 to D-1444, I-900, I-1916): what each says of each sample is what the
// sample is, and a read narrowed by it runs.
type E = { a: string; b: number };

function text(v: unknown): v is string { return typeof v === "string"; }

function byWhile(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let i = 0;
  while (i < v.length) { if (typeof v[i] !== "string") return false; i++; }
  return true;
}
function down(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = v.length - 1; i >= 0; i--) { if (!text(v[i])) return false; }
  return true;
}
function whileDown(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let i = v.length;
  while (i > 0) { i--; if (typeof v[i] !== "string") return false; }
  return true;
}
function twoParts(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (let i = 0; ok && i < v.length; i++) { if (typeof v[i] !== "string") ok = false; }
  return ok;
}
function notEqual(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (let i = 0; i !== v.length; ++i) { if (typeof v[i] !== "string") return false; }
  return true;
}
function pairs(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (const [, e] of v.entries()) { if (typeof e !== "string") return false; }
  return true;
}
function byForEach(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  v.forEach((e) => { if (typeof e !== "string") ok = false; });
  return ok;
}
function asked(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  for (const e of v) { if (ok) ok = text(e); }
  return ok;
}
function counted(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  let wrong = 0;
  for (const e of v) { if (typeof e !== "string") wrong++; }
  return wrong === 0;
}
function listed(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  const errors: string[] = [];
  v.forEach((e, i) => { if (typeof e !== "string") errors.push(`${i} is no string`); });
  if (errors.length > 0) return false;
  return true;
}
function filtered(v: unknown): v is string[] {
  return Array.isArray(v) && v.filter((e) => typeof e !== "string").length === 0;
}
function filteredNamed(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  const wrong = v.filter((e) => !text(e));
  return wrong.length === 0;
}
function emptyFirst(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  if (v.length === 0) return true;
  return v.every(text);
}
function nested(v: unknown): v is string[][] {
  if (!Array.isArray(v)) return false;
  let ok = true;
  v.forEach((r) => {
    if (!Array.isArray(r)) { ok = false; return; }
    r.forEach((e) => { if (typeof e !== "string") ok = false; });
  });
  return ok;
}
function told(v: unknown, errors: string[]): v is E {
  if (typeof v !== "object" || v === null || !("a" in v)) { errors.push("no a"); return false; }
  const o = v as Record<string, unknown>;
  const found: string[] = [];
  if (typeof o.a !== "string") found.push("a");
  if (typeof o.b !== "number") found.push("b");
  for (const one of found) errors.push(one);
  return found.length === 0;
}
function flagAndList(v: unknown[], errors: string[]): v is string[] {
  let ok = true;
  for (const e of v) { if (typeof e !== "string") { ok = false; errors.push("wrong"); } }
  return ok;
}
function byName(v: { u: { a: unknown } }): v is { u: { a: string } } {
  const u = v.u;
  if (typeof u.a !== "string") { u.a = "set"; }
  return true;
}

const samples: unknown[] = [
  "s", null, {}, [], ["p", "q"], ["p", 1], [1, "p"], [null], [["r"], []], [["r"], [2]], [[], "r"],
  { a: "a", b: 1 }, { a: "a", b: "1" }, { a: 1 },
];
function marks(is: (v: unknown) => boolean): string {
  return samples.map((v) => (is(v) ? "1" : "0")).join("");
}
function reads(): string {
  let out = "";
  const errors: string[] = [];
  for (const v of samples) {
    if (byWhile(v)) out += v.map((e) => e.toUpperCase()).join("");
    if (counted(v)) out += v.join("").toUpperCase();
    if (byForEach(v)) out += v.length.toFixed(0);
    if (nested(v)) out += v.map((r) => r.join("+")).join("/");
    if (told(v, errors)) out += v.a + v.b.toFixed(1);
  }
  const some: unknown[] = ["x", 2, "y", null];
  const all: unknown[] = ["x", "y"];
  out += flagAndList(some, errors) ? some.join("").toUpperCase() : "-";
  out += flagAndList(all, errors) ? all.map((e) => e.toUpperCase()).join("") : "-";
  const held: { u: { a: unknown } } = { u: { a: 1 } };
  out += byName(held) ? held.u.a.toUpperCase() : "-";
  return `${out};${errors.join(".")}`;
}

function main(): string {
  return [
    marks((v) => byWhile(v)), marks((v) => down(v)), marks((v) => whileDown(v)), marks((v) => twoParts(v)),
    marks((v) => notEqual(v)), marks((v) => pairs(v)), marks((v) => byForEach(v)), marks((v) => asked(v)),
    marks((v) => counted(v)), marks((v) => listed(v)), marks((v) => filtered(v)), marks((v) => filteredNamed(v)),
    marks((v) => emptyFirst(v)), marks((v) => nested(v)), marks((v) => told(v, [])), reads(),
  ].join(",");
}
