// result: ["b",1,"u","z4",true,"m7","d"]
// A write of a variable through `satisfies` narrows it as the bare write
// does (PRF-031, O-203), and the place takes a read that may find no value.
let held: string | undefined = "x";
function narrowed(x: string | number): string { (x satisfies string | number) = "b"; return x.slice(0, 1); }
function counted(x: string | number): number { (x satisfies string | number) = "abc"; let n = x.length; (x satisfies string) = "q"; n = n - x.length - 1; return n; }
function stored(xs: string[]): string { (held satisfies string | undefined) = xs[4]; return held === undefined ? "u" : held; }
function keyed(o: { a: number; z: number }, k: "a" | "z"): string { if (o.a > 0) { (k satisfies "a" | "z") = "z"; } return k + String(o[k]); }
function looped(xs: (string | number)[], x: string | number): boolean { let all = true; for ((x satisfies string | number) of xs) { if (typeof x === "string") { all = all && x.length > 0; } } return all && typeof x === "number"; }
function pattern(xs: (string | number)[], x: string | number): string { [(x satisfies string | number) = 7] = xs; return typeof x === "string" ? x : "m" + String(x); }
function closed(p: string | undefined = "d"): string { (p satisfies string | undefined) = "d"; const r = (): string => p; return r(); }
function main(): string {
  return JSON.stringify([narrowed(1), counted(2), stored(["a"]), keyed({ a: 1, z: 4 }, "a"), looped(["a", 1], ""), pattern([], ""), closed()]);
}
