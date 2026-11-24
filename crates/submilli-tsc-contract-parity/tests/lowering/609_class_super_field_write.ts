// result: 0
// `super.x` of a base's field written under a suppression directive (the
// pin's TS2855): JavaScript writes the instance's own property, as
// `this.x` does, through `=`, a pattern and a loop.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Base {
  x: number = 1;
  y: string = "a";
}
class Derived extends Base {
  set1(): void {
    // @ts-ignore
    super.x = 2;
  }
  set2(): void {
    // @ts-ignore
    [super.x] = [3];
  }
  set3(): void {
    // @ts-ignore
    for (super.y of ["b", "c"]) {
    }
  }
  set4(): number {
    // @ts-ignore
    return (super.x = 7);
  }
}
function main(): number {
  const d = new Derived();
  d.set1();
  check(d.x === 2, 1);
  d.set2();
  check(d.x === 3, 2);
  d.set3();
  check(d.y === "c", 3);
  check(d.set4() === 7 && d.x === 7, 4);
  check(Object.keys(d).join() === "x,y", 5);
  return failed;
}
