// result: a3|b1|3|1|4|307|105|0|1|3|1:2:true|2:4:false|3|2|3|a,1,2|a2|7|2|a|true|2|3|a2|2|13|3|3|1|2|1
// Calls of a rest parameter of a variadic tuple's type (`...args:
// [string, ...U]`, `[...U, number]`, `[string?, ...U]`, `[string, ...U,
// boolean]` after a fixed parameter; CD-032, INT-091): of a method, a
// closure, an interface's member, a function value, with type arguments
// written, with a spread of an array or a tuple among the arguments (a
// spread may fill the suffix), forwarding the rest by a spread, a
// generic flow of the instance, and a rest of a union with a variadic
// member (of one member, and viewed as the union).
class C { m<U extends unknown[]>(...args: [string, ...U]): string { return args[0] + args.length; } }
const cl = <U extends unknown[]>(...args: [string, ...U]): number => args.length;
// (PRF-020, D-933) a readonly constraint: `f` is instantiated with a tuple,
// which a mutable array constraint rejects (`array-invariance`).
function f<U extends readonly unknown[]>(...args: [string, ...U]): number { return args.length; }
function g<U extends unknown[]>(...args: [...U, number]): number { return args.length * 100 + (args[args.length - 1] as number); }
function opt<U extends unknown[]>(...args: [string?, ...U]): number { return args.length; }
function mid<U extends unknown[]>(n: number, ...args: [string, ...U, boolean]): string { return n + ":" + args.length + ":" + String(args[args.length - 1]); }
interface I { m<U extends unknown[]>(...args: [string, ...U]): number }
const o: I = { m: (...args) => args.length };
function joined<U extends unknown[]>(...args: [string, ...U]): string { return args.join(","); }
// (PRF-020, D-933) readonly bounds on `rest`, `tail` and `apply`: `T`/`U`
// escapes (the result, or `fn`), and the tuple inferred for it fails a
// mutable `unknown[]` bound (`array-invariance`).
function rest<T extends readonly unknown[]>(...xs: [number, ...T]): T { return xs.slice(1) as unknown as T; }
function last<U extends unknown[]>(...args: [...U, number]): number { return args[args.length - 1] as number; }
function tail<T extends readonly unknown[]>(...xs: [unknown, ...T]): T { const [, ...r] = xs; return r; }
function inner(...xs: unknown[]): number { return xs.length; }
function outer<U extends unknown[]>(...args: [string, ...U]): number { return inner(...args); }
function fixedFirst(a: string, ...xs: unknown[]): string { return a + xs.length; }
function intoFixed<U extends unknown[]>(...args: [string, ...U]): string { return fixedFirst(...args); }
function forward<V extends unknown[]>(...args: [string, ...V]): number { return f(...args); }
function inner2<U extends unknown[]>(n: number, ...args: [string, ...U]): number { return n + args.length; }
function outer2<V extends unknown[]>(...args: V): number { return inner2(10, "s", ...args); }
function apply<U extends readonly unknown[]>(fn: (...a: [string, ...U]) => number, ...args: [string, ...U]): number { return fn(...args); }
function union<U extends unknown[]>(...args: [string, ...U] | [number]): number { return args.length; }
function tagged<U extends unknown[]>(...args: ["a", ...U] | ["b", number]): number { return args.length; }
function pick(): "a" | "b" { return "b"; }
function main(): string {
  const c = new C();
  const xs: number[] = [1, 2, 3];
  const ss: string[] = ["p", "q"];
  const t: [number, number] = [1, 2];
  const h = f;
  const r = rest(1, "a", 2);
  const tl = tail(1, "a", true);
  const k = pick();
  return [
    c.m("a", 1, 2), c.m("b"), cl("a", 1, true), cl("b"), f("a", ...xs), g(...ss, 7), g(5),
    opt(), opt("a"), opt("a", 1, 2), mid(1, "a", true), mid(2, "b", 9, 8, false), o.m("a", 1, 2),
    h("a", 1), f<[number, boolean]>("a", 1, true), joined("a", ...t), r[0] + r[1], last("x", 7),
    tl.length, tl[0], tl[1], forward("a", true), outer("a", 1, 2), intoFixed("a", 1, 2), forward("x", 1),
    outer2(1, 2), apply((...a) => a.length, "x", 1, 2), union("a", 1, 2), union(3), tagged(k, 1),
    f("only"),
  ].join("|");
}
