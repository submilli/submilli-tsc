// throws: TypeError: 3
// A failing run after a call of an instantiation expression (INT-073,
// I-360).
function id<T>(x: T): T { return x; }
function main(): number {
  const f = id<number>;
  throw new TypeError(String((id<number>)(f(3))));
}
