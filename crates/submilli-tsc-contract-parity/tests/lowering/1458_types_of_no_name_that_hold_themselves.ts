// result: true,true,3,1,3,true,z,4,function,1,2,true
// Types of no name that hold themselves, each written in the tree as an alias
// synthesized for it (INT-461, D-1857): a function that returns itself, an
// object whose method returns it, a chain of calls, a value `Object.assign`
// makes, a static private method, and a local alias of a generic signature
// that names its type parameter in its result (I-3148).
function itself() { return itself; }
function written(n: number): typeof written { return written; }
let count = 0;
const inc = () => { count++; return inc; };
function held() { const o = { n: 1, self() { return o; } }; return o; }
function chain(n: number) { return { n, next: () => chain(n + 1) }; }
class R {
  static #rec() { return R.#rec; }
  static same(): boolean { return R.#rec()()() === R.#rec; }
}
function outer<A>(a: A): A {
  type L = <B>(x: B) => [A, L | null, B];
  const h: L = <B>(x: B): [A, L | null, B] => [a, h, x];
  return h("s")[0];
}
const merged = Object.assign({ a: 1 }, { f: () => itself });
const tree = { v: 1, kids: () => [tree] as (typeof tree)[] };
function depth(n: number) { return n === 0 ? null : { n, up: () => depth(n - 1) }; }
function main(): string {
  const g = itself();
  inc()()();
  const d = depth(2);
  return [
    g()() === itself, written(1)(2) === written, count, held().self().self().n,
    chain(1).next().next().n, R.same(), outer("z"), outer(4), typeof merged.f()(),
    tree.kids()[0]!.kids().length, d === null ? 0 : d.n, d?.up()?.up() === null,
  ].join();
}
