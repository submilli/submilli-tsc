// result: 0
// SUB-971's program (INT-035's deferral, D-310): `delete` of a class's
// initialized field through an optional view of it (the field is
// optional: its required form, which TypeScript accepts, is an error by
// `writable-member-invariance` since PRF-020); the field is gone after:
// `in` is false, `Object.keys` leaves it out and a read of it through the
// view is `undefined`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
// (PRF-020, D-933) `p` is declared optional (still initialized): a
// required writable field no longer holds at the view's optional `p`.
class R {
  p?: number = 1;
  q: string = "q";
}
function remove(o: { p?: number }): boolean {
  return delete o.p;
}
function read(o: { p?: number }): number | undefined {
  return o.p;
}
function main(): number {
  const r = new R();
  check("p" in r && Object.keys(r).length === 2, 1);
  check(remove(r), 2);
  check(!("p" in r) && Object.keys(r).length === 1 && Object.keys(r)[0] === "q", 3);
  check(read(r) === undefined && r.q === "q", 4);
  return failed;
}
