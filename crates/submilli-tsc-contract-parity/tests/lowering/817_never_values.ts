// result: 0
// A value TypeScript types `never` that holds a value at run time (a
// `never[]` a `number[]` parameter filled, INT-119, D-665): a template
// converts each substitution by ToString, and `&&`, `||` and `??` keep
// both operands, as JavaScript evaluates them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function fill(list: number[], value: number): void {
  list.push(value);
}
function main(): number {
  const filled = { list: [] };
  // (A cast, as row `array-invariance` refuses the array itself there, PRF-388.)
  fill(filled.list as number[], 41);
  fill(filled.list as number[], 0);
  check(`${filled.list[0]}${filled.list[0]}` === "4141", 1);
  check(`${filled.list[0]}${filled.list[1]}!` === "410!", 2);
  check((filled.list[0] && 5) === 5, 3);
  check((filled.list[1] && 5) === 0, 4);
  check((filled.list[1] || 6) === 6, 5);
  check((filled.list[0] || 6) === 41, 6);
  check((filled.list[1] ?? 7) === 0, 7);
  return failed;
}
