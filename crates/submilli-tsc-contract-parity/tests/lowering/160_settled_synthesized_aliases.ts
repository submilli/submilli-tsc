// result: 0
// Synthesized aliases completed inside one another's applications, at a
// type parameter, tested at run time through generic calls; and an enum
// read in `main` after a call that cannot reach `main`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const start = Math.max(1, 2);
enum Level {
  Low = 1,
  High = 4,
}
interface B<T> {
  v: T;
  m(a: Readonly<B<T>>): Partial<B<T>>;
}
type P<X> = { i: Partial<Q<X>> | null; t: X };
type Q<X> = { k: Partial<Q<X>> | null; m: (z: number) => Partial<P<X>> };
function id<U>(x: U): U {
  return x;
}
function pass<X>(p: Partial<P<X>> | null): Partial<P<X>> | null {
  return id<Partial<P<X>> | null>(p);
}
function main(): number {
  check(String(id<B<number> | null>(null)) === "null", 1);
  check(String(pass<string>(null)) === "null", 2);
  check(Level.High + start === 6, 3);
  return failed;
}
