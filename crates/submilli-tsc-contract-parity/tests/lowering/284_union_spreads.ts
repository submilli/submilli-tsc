// result: 0
// A spread of a union of object types makes an object literal of a union
// type (INT-032): the literal is built by name at run time, as `{}`, and
// viewed as the union TypeScript gives it; a union that is one object type
// and values that copy nothing spreads as that type's partial form.
type A = { kind: "a"; a: number };
type B = { kind: "b"; b: string };
interface P { p: number }
interface Q { q: string }
function kindOf(v: A | B): string { return ({ ...v }).kind; }
function nested(v: A | B | undefined): number { return Object.keys({ ...{ ...v } }).length; }
function keyed(v: A | B, key: string): number { return Object.keys({ [key]: 1, ...v }).length; }
function merged(c: boolean): number { const o = { ...(c ? { a: 1 } : {}) }; return o.a ?? 0; }
function around(v: A | B): number { const o = { z: 0, ...v, w: 2, a: 4 }; return o.kind === "b" ? o.z + o.w + o.a : 0; }
function ifaces(v: P | Q): boolean { const o = { ...v, c: true }; return "p" in o && o.c; }
function main(): number {
  if (kindOf({ kind: "b", b: "x" }) !== "b") return 1;
  if (nested(undefined) !== 0 || nested({ kind: "a", a: 1 }) !== 2) return 2;
  if (keyed({ kind: "a", a: 2 }, "q") !== 3) return 3;
  if (merged(true) !== 1 || merged(false) !== 0) return 4;
  if (around({ kind: "b", b: "y" }) !== 6) return 5;
  if (!ifaces({ p: 1 }) || ifaces({ q: "s" })) return 6;
  const ab: A | B = { kind: "a", a: 5 };
  const copy = { ...ab };
  if (copy.kind !== "a" || copy.a !== 5) return 7;
  return 0;
}
