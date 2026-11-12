// result: 0
// Unions: a value that may be `undefined` or `null`, declared, passed,
// returned and through a generic function, whose result is cast to the
// union at run time; `null` and `undefined` as values.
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
function orNothing(s: string, at: number): string | undefined {
  return s.at(at);
}
function show(value: string | undefined): string {
  return String(value);
}
function main(): number {
  const first: string | undefined = orNothing("abc", 0);
  const none = orNothing("abc", 9);
  check(show(first) === "a", 1);
  check(show(none) === "undefined", 2);
  check(JSON.stringify(id(first)) === "\"a\"", 3);
  check(show(id(none)) === "undefined", 4);
  const code: number | undefined = "abc".codePointAt(1);
  check(String(code) === "98", 5);
  const n: null = null;
  const u: undefined = undefined;
  check(String(n) === "null", 6);
  check(String(u) === "undefined", 7);
  const either: string | number = id<string | number>("two");
  check(String(either) === "two", 8);
  const other = id<string | number>(2);
  check(String(other) === "2", 9);
  const maybe: number | null = id<number | null>(null);
  check(String(maybe) === "null", 10);
  return failed;
}
