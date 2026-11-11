// result: 0
// console: LOUD 3.50
// A method called through a type parameter's bound.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function shout<T extends string>(x: T): string {
  return x.toUpperCase();
}
function fixed<T extends number>(x: T, digits: number): string {
  return x.toFixed(digits);
}
function starts<T extends string>(x: T, prefix: string): boolean {
  return x.startsWith(prefix);
}
function padded<T extends string>(x: T): string {
  return x.trim().padStart(4, "*");
}
function main(): number {
  check(shout("loud") === "LOUD", 1);
  check(fixed(3.5, 2) === "3.50", 2);
  check(fixed(2, 0) === "2", 3);
  check(starts("prefix", "pre"), 4);
  check(!starts("prefix", "fix"), 5);
  check(padded(" ab ") === "**ab", 6);
  console.log(shout("loud"), fixed(3.5, 2));
  return failed;
}
