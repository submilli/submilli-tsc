// result: 0
// A member called through a cast to a type its own is assignable to
// (INT-073, I-340): JavaScript erases the cast and calls the member on its
// receiver (a static method reads its class through `this`, an array's
// built-in its array), the result viewed as the cast's; through `<F>`, a
// `satisfies`, a `!` between casts, a field's function, an instance's
// method and a generic class's instance's.
class C {
  static s = 2;
  static m(): number { return this.s; }
  static n(x: number): number { return this.s + x; }
  static o?(): number { return this.s * 10; }
  k = 3;
  i(x: number): number { return this.k * x; }
}
class G<T> { constructor(public v: T) {} get(): T { return this.v; } }
type F = { f: (x: number) => number };
function main(): number {
  if ((C.m as () => unknown)() !== 2) return 1;
  if ((<(x: number) => unknown>C.n)(5) !== 7) return 2;
  if ((new C().i as (x: 1) => unknown)(1) !== 3) return 3;
  const xs = [1];
  if ((xs.push as (x: number) => unknown)(4) !== 2 || xs.length !== 2) return 4;
  if ((((C.o as () => number) satisfies () => number)! as () => number)() !== 20) return 5;
  const o: F = { f: (x: number) => x + 1 };
  if ((o.f as (x: 1) => unknown)(1) !== 2) return 6;
  if ((new G<number>(9).get as () => unknown)() !== 9) return 7;
  if ((C.m as () => number | undefined)?.() !== 2) return 8;
  return 0;
}
