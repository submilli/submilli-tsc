// result: 0
// Arguments of no one member of a rest parameter's union but of the union
// (INT-083, I-408, I-409, D-485): a generic function's, as the tuple of its
// declared slots viewed as the declared union (written, spread, after a
// spread at a fixed position); a plain function's after a spread at a
// fixed position, as the tail of the arguments viewed as the union; a
// spread across the rest's position; a tuple of optional elements at the
// fixed parameters (the run time's positions); a tagged template's; a
// generic function value's and a generic class's constructor's. (PRF-158)
// optional-spread-last: `opt`'s union has a member for the shorter tuple.
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
function g<T>(...xs: ["a", T] | ["b", T]): string { return xs[0] + String(xs[1]); }
function h<T>(a: T, ...xs: ["a", T] | ["b", T]): string { return xs[0] + String(a) + String(xs[1]); }
function f(a: number, ...xs: ["a", number] | ["b", number]): string { return xs[0] + String(a + xs[1]); }
function three(...xs: ["a", number] | ["b", number] | ["c", string]): string { return xs[0] + String(xs[1]); }
function across(a: number, ...xs: [number] | [string, string]): number { return a * 10 + xs.length; }
function opt(a: number, ...xs: [] | [number | undefined] | [string, string]): number { return a * 10 + xs.length; }
function t(...xs: [readonly string[], "a"] | [readonly string[], "b"]): string { return xs[0][0] + xs[1]; }
function key(k: "a" | "b"): "a" | "b" { return k; }
class G<T> { s: string; constructor(...xs: ["a", T] | ["b", T]) { this.s = xs[0] + String(xs[1]); } }
function main(): number {
  const a = key("a");
  const b = key("b");
  if (g(a, 1) + g(b, 2) !== "a1b2") return 1;
  log = "";
  if (g(L("k", b), L("v", true)) !== "btrue" || log !== "kv") return 2;
  const pair: ["a" | "b", number] = [b, 4];
  if (g(...pair) !== "b4") return 3;
  const one: [number] = [7];
  if (h(...one, a, 2) + h(...one, b, 3) !== "a72b73") return 4;
  if (f(...one, b, 2) !== "b9") return 5;
  log = "";
  if (f(...L("o", one), L("k", a), L("v", 1)) !== "a8" || log !== "okv") return 6;
  if (three(a, 1) + three(b, 2) !== "a1b2") return 7;
  const t2: [number, number] = [1, 2];
  if (across(...t2) !== 11) return 8;
  const t3: [number, string, string] = [2, "x", "y"];
  if (across(...t3) !== 22) return 9;
  const short: [number, number?] = [1];
  const long: [number, number?] = [1, 5];
  if (opt(...short) !== 10 || opt(...long) !== 11) return 10;
  if (t`x${a}` + t`y${b}` !== "xayb") return 11;
  const gv = g;
  if (gv(b, 3) + gv(...pair) !== "b3b4") return 12;
  if (new G(b, 5).s !== "b5") return 13;
  return 0;
}
