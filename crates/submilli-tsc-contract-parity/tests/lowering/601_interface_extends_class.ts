// result: 0
// An interface whose base is a class (INT-063): its members are the
// class's and its own; a subclass that implements it, an object literal of
// it (the class has no private member), and both read and called through
// the interface. (An array literal of both holds them at a place of the
// interface: their union would absorb the literal into the class P3, row
// `nominal-classes`' error, PRF-019.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Point {
  x = 1;
  y = 2;
  len(): number {
    return this.x + this.y;
  }
}
interface Point3 extends Point {
  z: number;
}
class P3 extends Point implements Point3 {
  z = 3;
}
function sum(p: Point3): number {
  return p.x + p.y + p.z + p.len();
}
function main(): number {
  check(sum(new P3()) === 9, 1);
  const lit: Point3 = { x: 1, y: 1, z: 1, len: (): number => 10 };
  check(sum(lit) === 13, 2);
  const p3: Point3 = new P3();
  const ps: Point3[] = [p3, lit];
  check(ps.map((p) => p.z).join() === "3,1", 3);
  return failed;
}
