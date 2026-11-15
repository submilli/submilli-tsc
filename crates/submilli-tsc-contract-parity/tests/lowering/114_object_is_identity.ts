// result: 0
// Object.is of two objects is their identity: two parsed objects or
// arrays of the same content are two objects, and an object is itself.
// Row `object-is-identity`: until `3f7ba121` (SUB-2259) the back end
// compared objects by their structure.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  const a: unknown = JSON.parse("{\"a\":1}");
  const b: unknown = JSON.parse("{\"a\":1}");
  check(Object.is(a, a), 1);
  check(!Object.is(a, b), 2);
  check(!Object.is(JSON.parse("[1,2]"), JSON.parse("[1,2]")), 3);
  check(!Object.is(JSON.parse("{}"), JSON.parse("{}")), 4);
  check(!Object.is(JSON.parse("{\"a\":1}"), JSON.parse("{\"a\":2}")), 5);
  return failed;
}
