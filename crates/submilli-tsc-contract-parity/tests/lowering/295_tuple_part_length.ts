// result: 0
// A tuple part's own `length` of an intersection (INT-033, I-172, D-264):
// `Array`'s `length` of the value viewed as the tuple part, as a plain
// tuple's is read; by a literal key, a key that is a name, through an
// alias, a read-only tuple, a union's group and a type parameter's bound.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const L = "length";
type P = [number, number];
function n(t: [number, string] & { extra?: number }): number { return t.length + t["length"] + t[L]; }
function al(t: P & { extra?: number }): number { return t.length; }
function ro(t: readonly [number, number, number] & { extra?: number }): number { return t.length; }
function un(t: ([number, string] & { extra?: number }) | string): number { return t.length; }
function bd<T extends [number, string] & { extra?: number }>(t: T): number { return t.length; }
function main(): number {
  check(n([1, "a"]) === 6, 1);
  check(al([1, 2]) === 2, 2);
  check(ro([1, 2, 3]) === 3, 3);
  check(un([1, "a"]) === 2 && un("abc") === 3, 4);
  check(bd([1, "a"]) === 2, 5);
  return failed;
}
