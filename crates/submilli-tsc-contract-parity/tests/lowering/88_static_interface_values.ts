// result: 3
// console: true false true true false
// console: function Boolean() { [native code] }
// The built-in in places of the type of an interface of static dispatch:
// a local, a parameter, a result, a global that is assigned, a value of a
// type parameter bounded by the type, and through a function type. Each
// call reaches `Boolean`. (A script's own function in such places: scripts
// 100 and 101.)
function call(f: BooleanConstructor, v: unknown): boolean {
  return f(v);
}
function pick(): BooleanConstructor {
  return Boolean;
}
function through<T extends BooleanConstructor>(x: T, v: unknown): boolean {
  return x(v);
}
function id<T>(x: T): T {
  return x;
}
function held(c: BooleanConstructor): number {
  return 3;
}
let kept: BooleanConstructor = Boolean;
function main(): number {
  const local: BooleanConstructor = Boolean;
  kept = pick();
  const made: () => BooleanConstructor = pick;
  console.log(local(1), call(kept, 0), pick()(1), through(Boolean, "a"), made()(""));
  console.log(String(id<BooleanConstructor>(Boolean)));
  const g: (c: BooleanConstructor) => number = held;
  return g(local);
}
