// result: 000001011000000000000000,000000010000000000000000,000000000001000000000000,000000000110000000000000,000000000110000000000000,000000000110000000000000,000000000100001000000000,000000000100000010000000,000000000000000000110010,100000000000000000000000,000000000111111111000000,000000000110000000000000,000000010000000000000000,.....I..J4.05.J.0.11AB2.a2...K..r/s-t..NONE.P.....2square0202
// Written guards whose proof follows a form of test (row `user-predicates`,
// O-43; D-1268 to D-1272, I-900, I-913, I-914): what each says of each sample
// is what the sample is, and a read narrowed by it runs.
type Pair = [string, number];
type Kind = { k: "a"; p?: string; q?: string } | { k: "b" };
const seen: number[] = [];

function text(v: unknown): v is string { return typeof v === "string"; }
function texts(v: unknown[]): v is string[] { return v.every(text); }

function byCast(v: unknown): v is { id: string } {
  if (typeof v !== "object" || v === null) return false;
  if (typeof (v as Record<string, unknown>).id !== "string") return false;
  return true;
}
function byNames(v: unknown): v is { id: string; n: number } {
  if (typeof v !== "object" || !Boolean(v)) return false;
  const o = v as Record<string, unknown>;
  const hasId = typeof o.id === "string";
  const hasN = typeof o.n === "number";
  if (!hasId || !hasN) return false;
  return true;
}
function pair(v: unknown): v is Pair {
  return Array.isArray(v) && v.length === 2 && typeof v[0] === "string" && typeof v[1] === "number";
}
function readonlyTexts(v: unknown): v is readonly string[] {
  return Array.isArray(v) && v.every((e) => typeof e === "string");
}
function bySome(v: unknown): v is string[] {
  return Array.isArray(v) && !v.some((e) => typeof e !== "string");
}
function byLoop(v: unknown): v is string[] {
  if (!Array.isArray(v)) return false;
  for (const e of v) {
    if (typeof e !== "string") return false;
  }
  return true;
}
function byCallback(v: unknown): v is { id: string }[] {
  if (!Array.isArray(v)) return false;
  const ok = v.every((e) => {
    if (typeof e !== "object" || e === null) return false;
    return "id" in e && typeof e.id === "string";
  });
  if (!ok) return false;
  return true;
}
function rows(v: unknown): v is string[][] {
  if (!Array.isArray(v)) return false;
  for (const r of v) {
    if (!Array.isArray(r)) return false;
    for (const e of r) {
      if (typeof e !== "string") return false;
    }
  }
  return true;
}
function kind(v: unknown): v is Kind {
  if (typeof v !== "object" || v === null || !("k" in v)) return false;
  if (v.k === "a") {
    if ("p" in v && v.p !== undefined && typeof v.p !== "string") return false;
    if ("q" in v && v.q !== undefined && typeof v.q !== "string") return false;
  } else if (v.k !== "b") return false;
  return true;
}
function byTry(v: unknown): v is string {
  try {
    return typeof v === "string";
  } catch {
    return false;
  }
}
// Past another guard of the array, and past a write that undoes nothing.
function counted(v: unknown): v is unknown[] {
  if (!Array.isArray(v)) return false;
  if (texts(v)) return true;
  return true;
}
function noted(v: unknown): v is string[] {
  if (!Array.isArray(v) || !texts(v)) return false;
  seen.push(v.length);
  return true;
}
class Check {
  static text(v: unknown): v is string { return typeof v === "string"; }
  private num(v: unknown): v is number { return typeof v === "number"; }
  item(v: unknown): v is { id: string; n: number } {
    return typeof v === "object" && v !== null && "id" in v && "n" in v
      && Check.text(v.id) && this.num(v.n);
  }
}
abstract class Shape { round(): this is Circle { return false; } }
class Circle extends Shape { r = 2; round(): this is Circle { return true; } }
class Square extends Shape { s = 3; }

const samples: unknown[] = [
  "x", 1, null, undefined, {}, { id: "i" }, { id: 1 }, { id: "j", n: 4 }, { id: "j", n: "4" },
  [], ["a", "b"], ["a", 1], [1, "a"], ["a", 1, 2], [{ id: "k" }], [{ id: 2 }], [["r"], ["s", "t"]], [["r"], [1]],
  { k: "a" }, { k: "a", p: "p" }, { k: "a", p: 1 }, { k: "a", q: 2 }, { k: "b", p: 1 }, { k: "c" },
];
function marks(is: (v: unknown) => boolean): string {
  return samples.map((v) => (is(v) ? "1" : "0")).join("");
}
function reads(): string {
  let out = "";
  const check = new Check();
  for (const v of samples) {
    if (!Array.isArray(v) && byCast(v)) out += v.id.toUpperCase();
    if (!Array.isArray(v) && byNames(v)) out += v.n.toFixed(1);
    if (pair(v)) out += v[0] + (v[1] + 1);
    if (bySome(v)) out += v.map((e) => e.length).join("");
    if (byLoop(v)) out += v.map((e) => e.toUpperCase()).join("");
    if (byCallback(v)) out += v.map((e) => e.id.toUpperCase()).join("");
    if (rows(v)) out += v.map((r) => r.join("-")).join("/");
    if (kind(v) && v.k === "a") out += (v.p ?? "none").toUpperCase();
    if (check.item(v)) out += v.id.length + v.n;
    if (noted(v)) out += v.length;
    out += ".";
  }
  const shapes: Shape[] = [new Circle(), new Square()];
  for (const s of shapes) out += s.round() ? s.r : "square";
  return out + seen.join("");
}
function main(): string {
  const check = new Check();
  return [
    marks((v) => !Array.isArray(v) && byCast(v)),
    marks((v) => !Array.isArray(v) && byNames(v)),
    marks((v) => pair(v)),
    marks((v) => readonlyTexts(v)),
    marks((v) => bySome(v)),
    marks((v) => byLoop(v)),
    marks((v) => byCallback(v)),
    marks((v) => rows(v)),
    marks((v) => kind(v)),
    marks((v) => byTry(v)),
    marks((v) => counted(v)),
    marks((v) => noted(v)),
    marks((v) => check.item(v)),
    reads(),
  ].join(",");
}
