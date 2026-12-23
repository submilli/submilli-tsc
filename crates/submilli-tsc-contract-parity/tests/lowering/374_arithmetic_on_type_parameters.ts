// result: 0
// An arithmetic, bitwise or relational operator on a type parameter's
// value (`t * 2`, `T extends number`; I-193, INT-042): the value viewed
// through its bound, as TypeScript reads it; the compound assignments and
// updates of names, properties and elements that read one.
// Since `e319ffe7` the back end tests a value viewed through its type
// parameter's bound against the type argument (I-868, row
// `erased-view-check`): in the ledger.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function arithmetic<T extends number>(t: T): string {
  return [t * 2, t - 1, t / 2, t % 3, t ** 2, t + t].join(",");
}
function bitwise<T extends number>(t: T): string {
  return [t & 6, t | 1, t ^ 3, t >> 1, t >>> 0, t << 2].join(",");
}
function bigints<T extends bigint>(t: T): bigint {
  return t * 2n + (t - 1n);
}
function literals<T extends 1 | 2>(t: T): number {
  return t + t;
}
function compare<T extends number>(t: T): boolean {
  return t < 2;
}
function relations<T extends number>(t: T): string {
  return [t > 2, t <= 2, t >= 3].join(",");
}
function compareStrings<T extends string>(a: T, b: T): boolean {
  return a >= b;
}
function compound<T extends number>(t: T): number {
  let n = 1;
  n += t;
  n *= t;
  return n;
}
function prefix<T extends number>(x: T): number {
  ++x;
  const y = --x;
  return y * 10 + x;
}
function member<T extends number>(o: { n: T }): number {
  const old = o.n++;
  --o.n;
  ++o.n;
  return old * 10 + o.n;
}
function element<T extends number>(xs: T[]): number {
  --xs[0];
  xs[1]++;
  return xs[0] * 10 + xs[1];
}
function mixed<T extends number>(x: bigint | number | T): string {
  x++;
  return String(x);
}
function narrowed<T>(t: T): number {
  if (typeof t === "number") {
    return t * 2;
  }
  return 0;
}
function concatenated<T extends string>(t: T, u: T): string {
  return t + u;
}
function appended<T extends string>(t: T): string {
  let s = "a";
  s += t;
  return s + `${t}`;
}
function main(): number {
  check(arithmetic(5) === "10,4,2.5,2,25,10", 1);
  check(bitwise(5) === "4,5,6,2,5,20", 2);
  check(bigints(3n) === 8n, 3);
  check(literals(2) === 4, 4);
  check(compare(1) && !compare(3), 5);
  check(compareStrings("b", "a") && !compareStrings("a", "b"), 6);
  check(relations(3) === "true,false,true" && relations(2) === "false,true,false", 14);
  check(compound(3) === 12, 7);
  check(prefix(1) === 11, 8);
  check(member({ n: 1 }) === 12, 9);
  check(element([5, 6]) === 47, 10);
  check(narrowed(4) === 8 && narrowed("x") === 0, 11);
  check(mixed(1) === "2" && mixed(5n) === "6", 12);
  check(concatenated("x", "y") === "xy" && appended("z") === "azz", 13);
  return failed;
}
