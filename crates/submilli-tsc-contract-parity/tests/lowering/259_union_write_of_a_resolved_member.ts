// result: 0
// A resolved member written by name on a union that holds a primitive
// (`toFixed` of a `number | { toFixed(): string }`, `at` of a
// `string | F`), as JavaScript writes the value's property (INT-030,
// review round 12).
function custom(): string { return "c"; }
function other(i: number): string | undefined { return "o"; }
type F = { at: (i: number) => string | undefined; v: number };
// (PRF-021, D-935) union-member-write: the writes are made on each member,
// narrowed by `typeof`.
function w(x: number | { toFixed(): string }): number { if (typeof x === "number") x.toFixed = custom; else x.toFixed = custom; return 0; }
function k(x: number | { toFixed(): string }): number { if (typeof x === "number") x["toFixed"] = custom; else x["toFixed"] = custom; return 0; }
function a(x: string | F): number { if (typeof x === "string") x.at = other; else x.at = other; return 0; }
function tee(): string { return "t"; }
function main(): number {
  const o = { toFixed: tee };
  w(o); if (o.toFixed() !== "c") return 1;
  k(o);
  const f: F = { at: other, v: 1 }; a(f);
  return 0;
}
