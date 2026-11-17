// result: 0
// The spread of a value of the script's interface type into an object
// literal (INT-032): its fields are the spread type TypeScript gives the
// value alone (`getSpreadType`), copied when the spread runs; a later
// member overwrites them, an optional field the value lacks keeps an
// earlier value, an interface that may be `undefined` copies nothing then,
// and an extended or generic interface copies its whole form.
interface Base { a: number }
interface Ext extends Base { b?: string }
interface Box<T> { v: T }
function fallback(e: Ext): string { const o = { b: "kept", ...e }; return o.b; }
function maybe(e: Ext | undefined): number { const o = { a: 9, ...e }; return o.a; }
function keyed(e: Ext, k: string): number { const o = { [k]: 1, ...e }; return o.a; }
function main(): number {
  const e: Ext = { a: 1 };
  const c = { ...e };
  if (c.a !== 1 || c.b !== undefined) return 1;
  if (fallback(e) !== "kept" || fallback({ a: 2, b: "own" }) !== "own") return 2;
  const over = { ...e, a: 5 };
  if (over.a !== 5) return 3;
  if (maybe(undefined) !== 9 || maybe({ a: 3 }) !== 3) return 4;
  const box: Box<string> = { v: "s" };
  const d = { ...box, w: 2 };
  if (d.v !== "s" || d.w !== 2) return 5;
  if (keyed(e, "z") !== 1) return 6;
  c.a = 7;
  if (e.a !== 1) return 7;
  return 0;
}
