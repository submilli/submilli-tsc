// result: 0
// A value's method called by a key of several names (INT-082, I-401,
// D-483): the receiver, the key and the arguments evaluated in order, then
// the method of the key's name called on the receiver; a built-in's, a
// union's by its values, and a class's instance's.
let log = "";
function L<T>(tag: string, v: T): T { log += tag; return v; }
function up(s: string, k: "toUpperCase" | "toLowerCase"): string { return L("r", s)[L("k", k)](); }
function pad(s: string, k: "padStart" | "padEnd"): string { return s[k](L("a", 3), "*"); }
function add(xs: number[], k: "push" | "unshift"): number { return xs[k](3); }
function take(xs: number[], k: "pop" | "shift"): number | undefined { return xs[k](); }
function find(v: string | string[], k: "indexOf" | "includes"): unknown { return v[k]("b"); }
enum M { U = "toUpperCase", L = "toLowerCase" }
function byEnum(s: string, k: M): string { return s[k](); }
class P {
  v = 1;
  a(x: number): number { return this.v + x; }
  b(x: number): number { return this.v * 10 + x; }
  c(x: number): number { return x * 100; }
}
function cls(o: P, k: "a" | "b" | "c"): number { return o[L("k", k)](L("x", 2)); }
function main(): number {
  log = "";
  if (up("aB", "toUpperCase") !== "AB" || up("aB", "toLowerCase") !== "ab" || log !== "rkrk") return 1;
  log = "";
  if (pad("x", "padStart") !== "**x" || pad("x", "padEnd") !== "x**" || log !== "aa") return 2;
  const xs = [1];
  if (add(xs, "push") !== 2 || add(xs, "unshift") !== 3 || xs.join(",") !== "3,1,3") return 3;
  if (take(xs, "pop") !== 3 || take(xs, "shift") !== 3 || xs.join(",") !== "1") return 4;
  if (find("abc", "indexOf") !== 1 || find(["a", "b"], "indexOf") !== 1 || find("abc", "includes") !== true || find(["a"], "includes") !== false) return 5;
  if (byEnum("aB", M.U) !== "AB" || byEnum("aB", M.L) !== "ab") return 6;
  log = "";
  if (cls(new P(), "a") !== 3 || cls(new P(), "b") !== 12 || cls(new P(), "c") !== 200 || log !== "kxkxkx") return 7;
  return 0;
}
