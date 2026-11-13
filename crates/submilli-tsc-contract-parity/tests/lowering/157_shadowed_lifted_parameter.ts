// result: 0
// A block's alias and interface whose own type parameter shadows the
// function's, called through.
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
function up(x: string): string {
  return x.toUpperCase();
}
function twice(x: number): number {
  return x * 2;
}
function run<T>(x: T, s: string): string {
  type B<T> = (y: T) => T;
  interface I<T> {
    (y: T): T;
  }
  const g: B<string> = id<B<string>>(up);
  const h: I<number> = id<I<number>>(twice);
  return g(s).concat(String(h(2)));
}
function main(): number {
  check(run(1, "ab") === "AB4", 1);
  return failed;
}
