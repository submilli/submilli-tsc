// result: 0
// A class's instance spread into an object literal, given to
// `JSON.stringify` and to `Object.keys`: its fields are its own properties
// (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Box {
  constructor(public v: number) {}
}
function main(): number {
  const b = new Box(3);
  const copy = { ...b };
  check(copy.v === 3, 1);
  const s = JSON.stringify(b);
  check(s === '{"v":3}', 2);
  const keys = Object.keys(b);
  check(keys.length === 1 && keys[0] === "v", 3);
  return failed;
}
