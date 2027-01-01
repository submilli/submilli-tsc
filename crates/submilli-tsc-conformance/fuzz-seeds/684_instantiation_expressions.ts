// result: 0
// Instantiation expressions (INT-073, I-360): a call of one is the call at
// those type arguments (a function's, a static method's that reads its
// class, an instance's method's, through `?.`, a class's and a host's
// `new`); one
// read as a value is
// the function instantiated there (a default filled in, a generic
// closure's, passed as a callback, a higher-order call's result fixed at
// its instance).
function id<T>(x: T): T { return x; }
function pick<T, U = string>(x: T, u?: U): string { return String(x) + String(u); }
function pipe<A, B>(f: (a: A) => B): (a: A) => B { return f; }
class C {
  static s = 1;
  static m<T>(x: T): number { return this.s; }
  id<T>(x: T): T { return x; }
}
class G<T> { constructor(public v: T) {} }
function main(): number {
  if ((id<number>)(3) !== 3) return 1;
  if ((C.m<string>)("q") !== 1) return 2;
  if ((new C().id<number>)(4) !== 4) return 3;
  if ((pick<number, boolean>)?.(1, true) !== "1true") return 4;
  const f = id<number>;
  if (f(5) !== 5) return 5;
  const p = pick<number>;
  if (p(2) !== "2undefined") return 6;
  const g = <T,>(x: T): T => x;
  const h = g<string>;
  if (h("w") !== "w") return 7;
  if ([1, 2].map(id<number>).join(",") !== "1,2") return 8;
  const q = pipe(id)<number>;
  if (q(6) !== 6 || (pipe(id)<number>)(7) !== 7) return 9;
  if (new (G<number>)(8).v !== 8) return 10;
  const map = new (Map<string, number>)();
  map.set("a", 1);
  if (map.size !== 1) return 11;
  return 0;
}
