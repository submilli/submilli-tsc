// result: 0
// The truth of a value of each type (INT-006), JavaScript's `ToBoolean`:
// in `? :`, `if`, `while` and under `!`. `0`, `NaN`, `-0`, the empty
// string, `null`, `undefined` and `false` are false; everything else is
// true, an empty array and a function too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function truth<T>(x: T): boolean {
  if (x) {
    return true;
  }
  return false;
}
function num(x: number): boolean {
  return x ? true : false;
}
function str(x: string): boolean {
  return x ? true : false;
}
function nul(x: null): boolean {
  return x ? true : false;
}
function und(x: undefined): boolean {
  return x ? true : false;
}
function uni(x: string | number | boolean | null | undefined): boolean {
  return x ? true : false;
}
function unk(x: unknown): boolean {
  return x ? true : false;
}
function arr(x: string[]): boolean {
  return x ? true : false;
}
function opt(x: string[] | undefined): boolean {
  return x ? true : false;
}
function lit(x: 0 | 1 | "" | "a"): boolean {
  return x ? true : false;
}
function one(): number {
  return 1;
}
function main(): number {
  check(num(1), 1);
  check(!num(0), 2);
  check(!num(NaN), 3);
  check(!num(-0), 4);
  check(num(-1), 5);
  check(num(Infinity), 6);
  check(str("a"), 7);
  check(!str(""), 8);
  check(str(" "), 9);
  check(str("0"), 10);
  check(!nul(null), 11);
  check(!und(undefined), 12);
  check(uni("a"), 13);
  check(!uni(""), 14);
  check(uni(2), 15);
  check(!uni(0), 16);
  check(uni(true), 17);
  check(!uni(false), 18);
  check(!uni(null), 19);
  check(!uni(undefined), 20);
  check(unk("a"), 21);
  check(!unk(""), 22);
  check(unk(2), 23);
  check(!unk(0), 24);
  check(!unk(NaN), 25);
  check(unk(true), 26);
  check(!unk(false), 27);
  check(!unk(null), 28);
  check(!unk(undefined), 29);
  check(unk("a,b".split(",")), 30);
  check(unk("".split("x")), 31);
  check(unk(one), 32);
  check(arr("".split(",")), 33);
  check(opt("a".split(",")), 35);
  check(!opt(undefined), 36);
  check(lit(1), 37);
  check(!lit(0), 38);
  check(lit("a"), 39);
  check(!lit(""), 40);
  check(truth("a"), 41);
  check(!truth(""), 42);
  check(truth(3), 43);
  check(!truth(0), 44);
  check(!truth(null), 45);
  check(!truth(undefined), 46);
  check(truth("a".split(",")), 47);
  check(truth(one), 48);
  check(!truth(false), 49);
  check(truth(true), 50);
  let n = 0;
  let i = 3;
  while (i) {
    n = n + i;
    i = i - 1;
  }
  check(n === 6, 51);
  return failed;
}
