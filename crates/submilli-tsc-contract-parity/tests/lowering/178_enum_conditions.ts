// result: 0
// Values of the script's enums in conditions and comparisons (INT-006):
// the truth of a numeric member (`0` is false), a comparison with a
// member, the member a chain of comparisons leaves, and a string enum
// or `null`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum Color {
  Red,
  Green,
  Blue,
}
enum Name {
  A = "a",
  B = "b",
}
function isRed(c: Color): boolean {
  return c === Color.Red;
}
function truthy(c: Color): boolean {
  return c ? true : false;
}
function rest(c: Color): number {
  if (c === Color.Red) {
    return 0;
  }
  if (c !== Color.Green) {
    const blue: Color.Blue = c;
    return blue;
  }
  return c;
}
function named(n: Name | null): string {
  if (n === null) {
    return "none";
  }
  return n === Name.A ? "first" : "second";
}
function main(): number {
  check(isRed(Color.Red), 1);
  check(!isRed(Color.Blue), 2);
  check(!truthy(Color.Red), 3);
  check(truthy(Color.Green), 4);
  check(rest(Color.Red) === 0, 5);
  check(rest(Color.Green) === 1, 6);
  check(rest(Color.Blue) === 2, 7);
  check(named(null) === "none", 8);
  check(named(Name.A) === "first", 9);
  check(named(Name.B) === "second", 10);
  return failed;
}
