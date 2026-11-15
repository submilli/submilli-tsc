// result: 0
// A property of an interface of static dispatch read from a computed
// value: the value is evaluated, once, and the property read. Row
// `static-property-receiver`: until `3f7ba121` (SUB-2245) the back end
// read the property as a constant and did not evaluate the value, so
// `calls` stayed 0.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let calls = 0;
function nums(): NumberConstructor {
  calls = calls + 1;
  return Number;
}
function show<T>(x: T): T {
  calls = calls + 1;
  return x;
}
function main(): number {
  const m = nums().MAX_SAFE_INTEGER;
  check(m === 9007199254740991, 1);
  check(calls === 1, 2);
  const e = show(Number).EPSILON;
  check(e > 0, 3);
  check(calls === 2, 4);
  return failed;
}
