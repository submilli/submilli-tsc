// result: 0
// Aliases declared in a generic function's body, whose values leave the
// function: there they are the types they name at the function's type
// arguments.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<U>(x: U): U {
  return x;
}
function widen<T>(x: T) {
  type A = T | string;
  const a: A = id<A>(x);
  return a;
}
function chain<T>(x: T) {
  type Chain = { v: T; next: Chain | null };
  const c: Chain | null = id<Chain | null>(null);
  return c;
}
function nested<T>(x: T, n: number) {
  type Link = { v: T; next: Link | null } | null;
  const a = id<Link>(null);
  if (n > 0) {
    const r = nested<string>("s", n - 1);
    check(String(r) === "null", 4);
  }
  return a;
}
function main(): number {
  check(String(nested<number>(1, 1)) === "null", 5);
  const r = widen(true);
  check(String(id(r)) === "true", 1);
  const s = widen(2);
  check(String(s) === "2", 2);
  const c = chain(1);
  check(String(id(c)) === "null", 3);
  return failed;
}
