// result: ann:5000,no,no,no,circle:3,rect:8,no,7:a,7:-,no,id:x,no id,2
// Guards of untyped data whose tests of each member show their type (PRF-006,
// D-1012): by the value's own path, a `const` of it, destructured members, a
// discriminant, a guard of a nested object, an optional member, and an
// assertion; and a caller's false branch of one.
interface Address { zip: number }
interface Person { name: string; address: Address }
type Shape = { kind: "circle"; r: number } | { kind: "rect"; w: number; h: number };
function isAddress(v: unknown): v is Address {
  return typeof v === "object" && v !== null && "zip" in v && typeof v.zip === "number";
}
function isPerson(v: unknown): v is Person {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  return typeof o.name === "string" && isAddress(o.address);
}
function isShape(v: unknown): v is Shape {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  switch (o.kind) {
    case "circle": return typeof o.r === "number";
    case "rect": return typeof o.w === "number" && typeof o.h === "number";
    default: return false;
  }
}
function isPair(v: unknown): v is { a: number; b?: string } {
  if (typeof v !== "object" || v === null) return false;
  const { a, b } = v as Record<string, unknown>;
  return typeof a === "number" && (b === undefined || typeof b === "string");
}
function mustHaveId(v: unknown): asserts v is { id: string } {
  if (typeof v !== "object" || v === null) throw new Error("no object");
  const o = v as Record<string, unknown>;
  if (typeof o.id !== "string") throw new Error("no id");
}
function person(v: unknown): string { return isPerson(v) ? v.name + ":" + String(v.address.zip) : "no"; }
function shape(v: unknown): string { return isShape(v) ? v.kind + ":" + String(v.kind === "circle" ? v.r : v.w * v.h) : "no"; }
function pair(v: unknown): string { return isPair(v) ? String(v.a) + ":" + (v.b ?? "-") : "no"; }
function id(v: unknown): string { try { mustHaveId(v); return "id:" + v.id; } catch (e) { return e instanceof Error ? e.message : "?"; } }
function other(v: Person | number): number { return isPerson(v) ? 0 : v + 1; }
function main(): string {
  return [
    person({ name: "ann", address: { zip: 5000 } }), person({ name: "bob", address: {} }), person("ann"), person(null),
    shape({ kind: "circle", r: 3 }), shape({ kind: "rect", w: 2, h: 4 }), shape({ kind: "rect", w: 2 }),
    pair({ a: 7, b: "a" }), pair({ a: 7 }), pair({ a: 7, b: 1 }),
    id({ id: "x" }), id({}), String(other(1)),
  ].join(",");
}
