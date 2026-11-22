// result: 0
// Functions of the global scope read as values (INT-052): a function of
// the prelude or of a namespace is the value of its declaration, the same
// value at every read, called through it, passed to a function, held in a
// field and returned, by name and by a literal key. `map(parseInt)`
// passes the index as the radix, as JavaScript does.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function apply(f: (s: string) => number, s: string): number {
  return f(s);
}
function pick(c: boolean): (s: string) => number {
  return c ? parseInt : parseFloat;
}
function main(): number {
  const p = parseInt;
  check(p("12") === 12, 1);
  check(p("ff", 16) === 255, 2);
  check(["1", "2", "3"].map(parseInt).join(",") === "1,NaN,NaN", 3);
  check(apply(parseFloat, "2.5") === 2.5, 4);
  check(pick(true)("7.5") === 7, 5);
  check(pick(false)("7.5") === 7.5, 6);
  const a = isNaN;
  const b = isNaN;
  check(a === b, 7);
  check(a === isNaN, 8);
  check([1, NaN].map(isNaN).join(",") === "false,true", 9);
  check([-1, 2.5].map(Math.abs).join(",") === "1,2.5", 10);
  check([1.5, 2.5].map(Math.floor).join(",") === "1,2", 11);
  const holder = { f: Math.sqrt };
  check(holder.f(9) === 3, 12);
  check(typeof encodeURIComponent === "function", 13);
  check(["a b"].map(encodeURIComponent)[0] === "a%20b", 14);
  check(typeof isFinite === "function", 15);
  const abs = Math["abs"];
  check(abs(-4) === 4 && abs === Math.abs, 16);
  check(Math["PI"] > 3, 17);
  return failed;
}
