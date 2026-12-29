// result: 0
// A resolved member written by name on a union that holds a primitive
// (`toFixed` of a `number | { toFixed(): string }`, `at` of a
// `string | F`), as JavaScript writes the value's property (INT-030,
// review round 12).
function custom(): string { return "c"; }
function other(i: number): string | undefined { return "o"; }
type F = { at: (i: number) => string | undefined; v: number };
// (PRF-021, D-935) union-member-write: the writes are made on each member,
// narrowed by `typeof`. (PRF-024, D-949) method-slot-write: an assignment
// of a method is rejected since; `Object.assign` writes the object's own
// property alike, a field (`F`'s `at`) is written as before, and the
// primitive's arms, which no run reaches, have no accepted form.
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
function w(x: number | { toFixed(): string }): number { if (typeof x !== "number") Object.assign(x, { toFixed: custom } as object); return 0; }
function k(x: number | { toFixed(): string }): number { if (typeof x !== "number") Object.assign(x, { ["toFixed"]: custom } as object); return 0; }
function a(x: string | F): number { if (typeof x !== "string") x.at = other; return 0; }
function tee(): string { return "t"; }
function main(): number {
  const o = { toFixed: tee };
  w(o); if (o.toFixed() !== "c") return 1;
  k(o);
  const f: F = { at: other, v: 1 }; a(f);
  return 0;
}
