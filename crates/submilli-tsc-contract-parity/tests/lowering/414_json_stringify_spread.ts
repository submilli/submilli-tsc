// result: 0
// `JSON.stringify` with a spread argument (INT-044): the value, the
// replacer and the indent are the reads of their positions of the array
// of the written arguments, the value of its own type.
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
  const a: [number] = [1];
  check(JSON.stringify(...a) === "1", 1);
  const b: [{ x: number }, null, number] = [{ x: 1 }, null, 2];
  check(JSON.stringify(...b) === "{\n  \"x\": 1\n}", 2);
  const c: [null, string] = [null, "  "];
  check(JSON.stringify([1], ...c) === "[\n  1\n]", 3);
  const d: [{ y: string }, null?] = [{ y: "q" }];
  check(JSON.stringify(...d) === "{\"y\":\"q\"}", 4);
  return failed;
}
