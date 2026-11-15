// result: 0
// The truth of a value whose type is a union with an enum member that is
// falsy (INT-006): `E.Z` is `0` and `S.A` is `""`. Until `3f7ba121` the
// back end took such a member as truthy (row
// `enum-member-union-truthiness`, SUB-2293), and this script was in the
// ledger of upstream defects.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum E {
  Z,
  O,
}
enum S {
  A = "",
  B = "b",
}
function i(v: E.Z | "a"): string {
  return v ? "T" : "F";
}
function k(v: S.A | 1): string {
  return v ? "T" : "F";
}
function j(e: E | null, s: "a" | undefined): string {
  if (e) {
    return "truthy";
  }
  return (e ?? s) ? "T" : "F";
}
function main(): number {
  check(i("a") === "T", 1);
  check(i(E.Z) === "F", 2);
  check(k(1) === "T", 3);
  check(k(S.A) === "F", 4);
  check(j(E.O, "a") === "truthy", 5);
  check(j(null, "a") === "T", 6);
  check(j(E.Z, "a") === "F", 7);
  return failed;
}
