// result: 0
// A generic function's type parameters and the operators over them:
// `keyof T`, a utility type over a type parameter, a bound that is an
// object type or another type parameter, and a union type argument.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function key<T, K extends keyof T>(o: T, k: K): K {
  return k;
}
function partial<T>(x: Partial<T>): Partial<T> {
  return x;
}
function present<T>(x: NonNullable<T>): NonNullable<T> {
  return x;
}
function pick<T>(a: T, b: T): T {
  return a;
}
function sized<T extends { length: number }>(x: T): T {
  return x;
}
function inner<T extends string, U extends T>(x: U): number {
  return x.length;
}
function main(): number {
  const parts = "a,b".split(",");
  check(key(parts, "length") === "length", 1);
  check(String(pick<number | string>(1, "a")) === "1", 2);
  check(JSON.stringify(partial<string[]>([...parts])) === "[\"a\",\"b\"]", 3);
  check(present<string | undefined>("x") === "x", 4);
  check(sized("abc") === "abc", 5);
  check(sized(parts).length === 2, 6);
  check(inner("four") === 4, 7);
  check(JSON.stringify(id<[string, unknown][]>(Object.entries(parts))) === "[[\"0\",\"a\"],[\"1\",\"b\"]]", 8);
  return failed;
}
