// result: 0
// A spread of a value of a generic mapped type over a type parameter
// intersected with an object type (INT-077, I-464): `Partial<T> & { t?:
// 1 }`, `Readonly<T> & { t: 1 }`, `Partial<T> & { extra: number }` and
// `Pick<P, K> & { c: number }`: the copy holds every own field of the
// value, as JavaScript's does, beside a written property and after
// another spread; and an object rest of such a value, which holds every
// own field of the value but the names its pattern takes.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function has(o: object, name: string): boolean {
  return name in o;
}
function partial<T extends object>(o: Partial<T> & { t?: 1 }): { t?: 1 } {
  const r = { ...o };
  return r;
}
function frozen<T extends object>(o: Readonly<T> & { t: 1 }): number {
  const r = { ...o };
  return r.t;
}
function extra<T extends { w: number }>(o: Partial<T> & { extra: number }): number {
  const r = { ...o };
  return r.extra;
}
interface P {
  a: number;
  b: string;
}
function picked<K extends "a">(o: Pick<P, K> & { c: number }): number {
  const r = { ...o };
  return r.c;
}
function beside<T extends object>(o: Partial<T> & { t?: 1 }): number {
  const r = { ...o, b: 2 };
  return r.b;
}
function after<T extends object>(o: Partial<T> & { t?: 1 }, p: { q: number }): number {
  const r = { ...p, ...o };
  return r.q;
}
function rest<T extends object>(o: Partial<T> & { t?: 1; b: number }): boolean {
  const { b, ...r } = o;
  return b === 2 && has(r, "a") && !has(r, "b");
}
function main(): number {
  const copy = partial<{ a: number }>({ a: 1, t: 1 });
  check(copy.t === 1 && has(copy, "a"), 1);
  check(!has(partial<{ a: number }>({}), "t"), 2);
  check(frozen<{ a: number }>({ a: 1, t: 1 }) === 1, 3);
  check(extra<{ w: number }>({ w: 1, extra: 2 }) === 2, 4);
  check(picked<"a">({ a: 1, c: 3 }) === 3, 5);
  check(beside<{ a: number }>({ a: 1 }) === 2, 6);
  check(after<{ a: number }>({ a: 1 }, { q: 4 }) === 4, 7);
  check(rest<{ a: number }>({ a: 1, b: 2 }), 8);
  return failed;
}
