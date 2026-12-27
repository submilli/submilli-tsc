// result: 0
// A generic function's rest argument that is a read that finds no value, beside
// one whose type names `undefined`, is `undefined`, and the packed array is of
// the callee's own type parameter, of a function and of a function value (I-889). An enum `??` such a read as an
// operand of `||` (I-891, whose module did not load at PRF-031).
type Maybe = number | undefined;
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function all<T>(...xs: T[]): T[] {
  return xs;
}
function after<T>(first: T, ...xs: T[]): T[] {
  return xs;
}
function keyed<K, V>(k: K, ...xs: V[]): string {
  return String(k) + xs.length + String(xs[0]) + String(xs[1]);
}
function pair<T>(...xs: [T, T, T?]): string {
  return String(xs.length) + String(xs[0]) + String(xs[1]);
}
function either<T>(...xs: [T] | [T, T]): string {
  return String(xs.length) + String(xs[0]) + String(xs[1]);
}
class Holder {
  all<T>(...xs: T[]): T[] {
    return xs;
  }
}
const held = <T>(...xs: T[]): string => xs.map(String).join();
const later = <T>(first: T, ...xs: T[]): string => String(first) + "/" + xs.map(String).join();
const holder = { all: <T>(...xs: T[]): string => xs.map(String).join() };
function passed(f: <T>(...xs: T[]) => string, n: number[], u: Maybe): string {
  return f(n[0], u, n[1]);
}
function values(n: number[], u: Maybe, v: string, id: number): void {
  const inside = <T>(...xs: [T, T]): string => String(xs[0]) + String(xs[1]);
  const named = keyed;
  const given = all<Maybe>;
  check(held(n[1], u), `undefined,${v}`, id);
  check(later(u, n[1]), `${v}/undefined`, id + 1);
  check(holder.all(n[0], u), `1,${v}`, id + 2);
  check(passed(held, n, u), `1,${v},undefined`, id + 3);
  check(inside(n[1], u), `undefined${v}`, id + 4);
  check(named("k", n[1], u), `k2undefined${v}`, id + 5);
  check(texts(given(n[1], u)), `undefined,${v}`, id + 6);
}
function text(v: unknown, u: string | undefined): string {
  return held(JSON.stringify(v), u);
}
function texts(xs: Maybe[]): string {
  return xs.map(String).join();
}
function calls(n: number[], u: Maybe, id: number, v: string): void {
  check(texts(all(n[0], u)), `1,${v}`, id);
  check(texts(all(u, n[1], n[0])), `${v},undefined,1`, id + 1);
  check(texts(after(n[0], n[1], u)), `undefined,${v}`, id + 2);
  check(texts(all(n[1], u, ...n)), `undefined,${v},1`, id + 3);
  check(texts(new Holder().all(n[1], u, n[0])), `undefined,${v},1`, id + 4);
  check(keyed(n[1] ?? "k", n[1], u), `k2undefined${v}`, id + 5);
  check(pair(n[1], u), `2undefined${v}`, id + 6);
  check(either(u, n[1]), `2${v}undefined`, id + 7);
}
function threw(n: number[]): boolean {
  try {
    all(n[0], n[5]);
    return false;
  } catch (e) {
    return true;
  }
}
enum E { A = 1, B }
function chosen(a: E, xs: string[]): string {
  const held: E | string | undefined = a ?? xs[1];
  return String((a ?? xs[1]) || true) + String(held || true);
}
function main(): number {
  calls([1], undefined, 10, "undefined");
  calls([1], 3, 20, "3");
  values([1], undefined, "undefined", 40);
  values([1], 3, "3", 50);
  check(text("a", undefined) + text(undefined, "b"), '"a",undefinedundefined,b', 60);
  check(threw([1, 2, 3, 4, 5, 6]), false, 30);
  check(chosen(E.A, []) + chosen(E.B, []), "1122", 31);
  return failed;
}
