// result: 0
// The right operand of an operator TypeScript leaves out of its type flows
// to no slot of that type: a generic function there, itself or in a
// literal, a branch or an operator, is converted to nothing (PRF-034). The
// left operand is the value, or, where it is stale and gone, the generic
// function, whose results the caller tests.
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function id<T>(x: T): T {
  return x;
}
function pick(): (n: number) => string {
  return (n) => `s${n}`;
}
interface Named {
  m: (n: number) => string;
}
let held: ((n: number) => string) | null = null;
function clear(): void {
  held = null;
}
function yes(): boolean {
  return true;
}
function main(): number {
  const h = pick();
  const a = h || id;
  check(a(3), "s3", 1);
  const b = h ?? id;
  check(b(3), "s3", 2);
  const c = h || (<T,>(x: T): T => x);
  check(c(3), "s3", 3);
  const d = h || (yes() ? id : id);
  check(d(3), "s3", 4);
  const e = h || (h ?? id);
  check(e(3), "s3", 5);
  const named: Named = { m: pick() };
  const f = named || { m: id };
  check(f.m(3), "s3", 6);
  const list: (() => number)[] = [() => 3];
  const g = list ?? [id];
  check(g.length, 1, 7);
  held = pick();
  if (held !== null) {
    clear();
    const r = held || id;
    check(String(r(3)), "3", 8);
    let caught = "";
    try {
      caught = r(3) + "!";
    } catch (error) {
      caught = error instanceof TypeError ? "TypeError" : "another";
    }
    check(caught === "3!" || caught === "TypeError", true, 9);
  }
  // (An operand TypeScript keeps is converted to its slot.)
  const maybe: ((n: number) => number) | null = yes() ? null : (n) => n + 1;
  const kept: (n: number) => number = maybe ?? id;
  check(kept(3), 3, 10);
  return failed;
}
