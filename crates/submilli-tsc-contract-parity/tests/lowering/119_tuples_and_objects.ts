// result: 0
// Tuples and object types: the pairs of `Object.entries`, an iterator's
// result (an alias of a union of object types), declared, returned and
// through a generic function, whose result is tested by its shape.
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
function pairs(of: string[]): [string, unknown][] {
  return Object.entries(of);
}
function next(of: string[]): IteratorResult<[number, string]> {
  return of.entries().next();
}
function main(): number {
  const parts = "a,b".split(",");
  const entries = pairs(parts);
  check(entries.length === 2, 1);
  check(JSON.stringify(entries) === "[[\"0\",\"a\"],[\"1\",\"b\"]]", 2);
  const step = next(parts);
  check(JSON.stringify(id(step)) === JSON.stringify(step), 3);
  const keys: string[] = Object.keys(step);
  check(keys.length === 2, 4);
  check(keys.includes("value"), 5);
  check(keys.includes("done"), 6);
  const values: unknown[] = Object.values(step);
  check(values.length === 2, 7);
  check(JSON.stringify(id<[string, unknown][]>(entries)) === JSON.stringify(entries), 8);
  return failed;
}
