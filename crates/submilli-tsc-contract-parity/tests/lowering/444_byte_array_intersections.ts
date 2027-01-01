// result: 0
// An intersection of the prelude's byte array and an object type keeps
// its parts (`Uint8Array & { x?: unknown }`, outside the subset for the byte
// array's generic methods before INT-049): its elements are the byte
// array's, read by index, its members the parts'.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function read(u: Uint8Array & { x?: unknown }, i: number): number {
  return u[i] + u.length + (u.x === undefined ? 0 : 1);
}
function readBound<T extends Uint8Array>(u: T & { x?: unknown }, i: number): number {
  return u[i] + u.length;
}
function main(): number {
  // (PRF-020, D-933) held at the intersection by an assertion: a byte
  // array value lacks the optional member `x` it would be held at.
  // (PRF-396: of an `unknown`, so that the cast is not tested; one that is
  // fails, `1498`.)
  const u = new Uint8Array(3) as Uint8Array & { x?: unknown };
  u[1] = 7;
  check(read(u, 1) === 10, 1);
  check(readBound(u, 1) === 10, 2);
  check(read(u, 0) === 3, 3);
  return failed;
}
