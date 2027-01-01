// result: AB,A1,Xa,fOOtruetrue,3,8,zv2,7,3,4,true
// A string mapping of a mapping, of a template and of a type parameter, and an
// alias that stands for `Parameters` or `ReturnType` of its own parameter
// (INT-461, D-1859).
function widen(text: Uppercase<Lowercase<string>>): Uppercase<string> { return text; }
type N = Uppercase<`a${number}`>;
type A<S> = Lowercase<S & string> extends "foo" ? 1 : 0;
type D<S extends string> = Capitalize<Lowercase<S>> extends "Foo" ? 1 : 0;
type Getters<T> = { [K in keyof T as `get${Capitalize<K & string>}`]: () => T[K] };
function sum<S extends string>(s: S, a: A<S>, d: D<S>): string { return s + (a === 1) + (d === 1); }
function through<T>(t: Getters<T>): Getters<T> { return t; }

type Args<F extends (x: number) => unknown> = Parameters<F>;
type Ret<F extends (x: number) => unknown> = ReturnType<F>;
type Pair<F extends (x: number) => unknown> = { a: Args<F>; r: Ret<F> | null };
interface Memo<F extends (x: number) => unknown> { last: Args<F> | null; value: Ret<F> }
function first<F extends (x: number) => string>(f: F, m: Memo<F>): string { m.last = null; return String(m.value) + f(2); }
function get<F extends (x: number) => string>(f: F, x: Args<F>): Args<F> { return x; }
class C<F extends (x: number) => unknown> { constructor(public v: Ret<F>, public w: Args<F>) {} }
type Fn = (x: number) => string;
function main(): string {
  const n: N = "A1";
  const o: Capitalize<Lowercase<string>> = "Xa";
  const q = through<{ a: number }>({ getA: () => 3 });
  const p: Pair<(k: number) => number> = { a: [8], r: null };
  const c = new C<(a: number) => number>(3, [4]);
  const z: Memo<Fn> = { last: [1], value: "z" };
  return [
    widen("AB"), n, o, sum("fOO", 1, 1), q.getA(), p.a[0], first<Fn>((x: number) => "v" + x, z),
    get<Fn>((x: number) => "a", [7])[0], c.v, c.w[0], z.last === null,
  ].join();
}
