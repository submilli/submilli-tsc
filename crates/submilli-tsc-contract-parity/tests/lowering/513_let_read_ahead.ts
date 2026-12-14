// result: 0
// A `let` without an initializer read and written by a closure or a
// nested function created before its declaration (INT-022, D-362): its
// slot holds `undefined` until it is assigned, each read of TypeScript's
// type. (A module-level one whose type excludes `undefined` is row
// `required-initializer`'s error, PRF-002.)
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
  return failed;
}
