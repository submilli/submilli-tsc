// result: 0
// Types declared in blocks: an enum, an alias and an interface of a
// function's body, one name declared in two blocks, and an alias that
// lifts the type parameter of its function.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function local(): number {
  enum Level {
    Low = 1,
    High = 3,
  }
  type Score = number;
  const s: Score = Level.High + Level.Low;
  return s;
}
function shadow(): number {
  let total = 0;
  {
    type N = number;
    const a: N = 1;
    total = total + a;
  }
  {
    type N = string;
    const b: N = "22";
    total = total + b.length;
  }
  return total;
}
function lifted<T>(x: T): T {
  type Same = (y: T) => T;
  type Chain = { v: T; next: Chain | null };
  const f: Same | null = null;
  const c: Chain | null = id<Chain | null>(null);
  return x;
}
function id<U>(x: U): U {
  return x;
}
function main(): number {
  check(local() === 4, 1);
  check(shadow() === 3, 2);
  check(lifted("z") === "z", 3);
  return failed;
}
