// result: x,true,none,n2,sa,false,number 4,t,no,UP,6,[d]true,kept s,[x],[],object 1,null,other,6,8,undefined,2
// Conditions that tell less than TypeScript narrows by, each value read by the
// type that is left, and the narrowing that stays: a comparison with `true` or
// `false` (row `boolean-comparison-truthiness`, O-587), an operand that a later
// one writes past (row `later-operand-write`, O-588), a member read of the
// `false` of a `!(a || b)` (row `negated-chain-condition-narrowing`, O-589), a
// `case` of an object (row `switch-equality-overlap`, O-585) and a test for an
// object of a `void` (row `void-object-test`, O-586). PRF-159.
interface G {
  is(v: unknown): v is string;
}
const texts: G = { is: (v: unknown): v is string => typeof v === "string" };
function compared(b: boolean, q: "x" | undefined): string {
  const c = b || q;
  if (c === true) return "true";
  return q === undefined ? "none" : q;
}
function notFalse(b: boolean | null, x: string | number): string {
  const c = b && typeof x === "string";
  if (c === false) return "false";
  return typeof x === "string" ? "s" + x : "n" + String(x + 1);
}
function chained(o: G | undefined, x: string | number): string {
  if (o?.is(x) !== false) return typeof x === "string" ? x : "number " + String(x);
  return "no";
}
function plain(x: string | number): string {
  const c = typeof x === "string";
  if (c === false) return String(x);
  return x.toUpperCase();
}
function written(s0: string | null, d: string): string {
  let s = s0;
  let k = false;
  if ((k = s === null && (s = d) !== "")) {
    const now: string | null = s;
    return "[" + String(now) + "]" + String(k);
  }
  return "kept " + String(s);
}
function negated(q: "x" | "", z: string): string {
  if ((!(q || z))?.toString()) return "[" + q + "]";
  return "none";
}
type P = { a: number };
type Q = { b: number };
function shared(x: P | null, y: Q | null): string {
  switch (x) {
    case y:
      return x === null ? "null" : "object " + String(x.a);
    default:
      return "other";
  }
}
function kinds(x: { kind: "c"; r: number } | { kind: "s"; s: number }): number {
  switch (x.kind) {
    case "c":
      return x.r;
    default:
      return -x.s;
  }
}
function objects(f: () => P | void): string {
  const o: unknown = f();
  if (typeof o === "object" && o !== null && "a" in o && typeof o.a === "number") return String(o.a);
  return typeof o;
}
function texted(f: () => string | void): number {
  const o = f();
  return typeof o === "string" ? o.length : -1;
}
function main(): string {
  const both = { a: 1, b: 2 };
  return [
    compared(false, "x"),
    compared(true, "x"),
    compared(false, undefined),
    notFalse(null, 1),
    notFalse(true, "a"),
    notFalse(true, 1),
    chained(undefined, 4),
    chained(texts, "t"),
    chained(texts, 5),
    plain("up"),
    plain(6),
    written(null, "d"),
    written("s", "d"),
    negated("x", ""),
    negated("", ""),
    shared(both, both),
    shared(null, null),
    shared(both, null),
    String(kinds({ kind: "c", r: 7 }) + kinds({ kind: "s", s: 1 })),
    objects(() => ({ a: 8 })),
    objects(() => {}),
    String(texted(() => "abc") + texted(() => {})),
  ].join(",");
}
