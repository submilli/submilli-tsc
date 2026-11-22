// result: 0
// A method read off a value (INT-052) is JavaScript's built-in, unbound:
// where the read is only tested (its `typeof`, its truth under `!`, the
// left of `&&`, a comparison with `undefined` or `null`) it is a function,
// and its receiver runs first.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let reads = 0;
function text(): string {
  reads = reads + 1;
  return "abc";
}
function generic<T extends string>(x: T): string {
  return typeof x.charAt;
}
function arrays(xs: string[] | number[]): boolean {
  return typeof xs.push === "function" && !xs.indexOf === false;
}
function main(): number {
  const s = "abc";
  const xs = [1, 2];
  const m = new Map<string, number>();
  check(typeof s.charAt === "function", 1);
  check(typeof xs.map === "function", 2);
  check(!m.get === false, 3);
  check(m.has !== undefined, 4);
  check(xs.push !== null, 5);
  text().at;
  check(reads === 1, 6);
  check(typeof text().trim === "function" && reads === 2, 7);
  check(generic("q") === "function", 8);
  check(typeof s["slice"] === "function", 9);
  check(typeof Uint8Array.of === "function", 10);
  check(typeof (1.5).toFixed === "function", 11);
  check(arrays([1]) && arrays(["a"]), 12);
  const c: Console = console;
  check(typeof c.log === "function", 13);
  return failed;
}
