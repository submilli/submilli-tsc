// result: 0
// The sources of `Object.assign` that the rows of PRF-157 accept, and what a
// key read off its value gives: an index signature a member of the target
// takes, a computed key of the target's own, a call's value that is there.
interface S {
  n: number;
  s: string;
}
interface P {
  id: number;
}
class Q {
  x = 1;
  m(): number {
    return this.x;
  }
}
class Box<T> {
  v: T;
  w = 1;
  constructor(v: T) {
    this.v = v;
  }
  get(): T {
    return this.v;
  }
}
function set<K extends keyof S>(s: S, key: K, value: S[K]): void {
  Object.assign(s, { [key]: value });
}
function keyed(m: Record<string, number>, k: string): string {
  const r = Object.assign({ z: "a", n: 1 }, m);
  const v: number | string | undefined = r[k];
  return typeof v;
}
function optional(m: Record<string, number> | undefined, k: string): string {
  const v: number | string | undefined = Object.assign({ z: "a", n: 1 }, m)[k];
  return typeof v;
}
function onto<T extends object>(t: T, xs: number[]) {
  return Object.assign(t, xs);
}
function named<T extends object>(t: T, m: Record<string, number>) {
  return Object.assign(t, m);
}
function boxed<T>(b: Box<T>) {
  return Object.assign({ a: 1 }, b);
}
function listed<T>(xs: T[]) {
  return Object.assign({}, xs);
}
function merge<T extends object, U>(t: T, u: U): T & U {
  return Object.assign(t, u);
}
function current(ps: P[], id: number): number {
  const u: { cur: P } = { cur: { id: 0 } };
  Object.assign(u, { cur: ps.find((p) => p.id === id) ?? { id: -1 } });
  return u.cur.id;
}
function main(): number {
  const s: S = { n: 1, s: "a" };
  set(s, "n", 5);
  set(s, "s", "b");
  if (JSON.stringify(s) !== '{"n":5,"s":"b"}') return 1;
  const names: Record<string, string> = { s: "c" };
  Object.assign(s, names);
  if (JSON.stringify(s) !== '{"n":5,"s":"c"}') return 2;
  if (keyed({}, "z") !== "string" || keyed({ q: 1 }, "q") !== "number") return 3;
  if (optional(undefined, "z") !== "string" || optional({ q: 1 }, "x") !== "undefined") return 4;
  const at: number = 0;
  if (typeof onto({ 0: true }, [])[at] !== "boolean") return 5;
  if (typeof onto({ 0: true }, [4])[at] !== "number") return 5;
  const key: string = "a";
  const a: number | string | undefined = named({ a: "x" }, { b: 1 })[key];
  if (a !== "x") return 6;
  const box = boxed(new Box("t"));
  if (box.v !== "t" || box.w + box.a !== 2) return 7;
  const first: string | undefined = listed(["l"])[at];
  if (first !== "l") return 8;
  if (merge({ a: 1 }, { b: 2 }).b !== 2 || merge(new Q(), { c: 3 }).m() !== 1) return 9;
  return current([{ id: 4 }], 4) + current([], 4) - 3;
}
