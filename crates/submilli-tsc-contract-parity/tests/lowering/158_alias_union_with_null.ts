// result: 0
// Aliases that name themselves with `null` or as an optional member
// inside their own union, which the checker flattens without the alias.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type A = { b: A | null } | string;
type Opt = { kids?: Opt } | string;
function id<U>(x: U): U {
  return x;
}
function main(): number {
  check(String(id<A>("a")) === "a", 1);
  check(String(id<Opt>("o")) === "o", 2);
  check(String(id<A | null>(null)) === "null", 3);
  return failed;
}
