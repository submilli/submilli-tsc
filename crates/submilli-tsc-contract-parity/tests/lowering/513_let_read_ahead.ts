// result: 0
// A `let` without an initializer read and written by a closure or a
// nested function created before its declaration (INT-022, D-362): its
// slot holds `undefined` until it is assigned, each read of TypeScript's
// type; a global read by a closure before its first write likewise.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let late: number;
const readLate = (): number => late + 1;
function main(): number {
  check(String(readLate()) === "NaN", 1);
  const g = (): number => x;
  let x: number;
  x = 1;
  check(g() === 1, 2);
  const set = (): void => {
    y = "s";
  };
  let y: string;
  set();
  const readY = (): string => y;
  check(readY() === "s", 3);
  let out = "";
  for (let i = 0; i < 2; i++) {
    const r = (): number => z * 2;
    let z: number;
    z = i;
    out += r();
  }
  check(out === "02", 4);
  function nested(): number {
    return w * 3;
  }
  let w: number;
  w = 2;
  check(nested() === 6, 5);
  late = 5;
  check(readLate() === 6, 6);
  return failed;
}
