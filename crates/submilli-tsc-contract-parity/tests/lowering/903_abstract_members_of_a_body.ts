// result: 0
// Abstract members of a body (the pin's TS1245, TS1318 and TS1243, each
// under a suppression directive; INT-071, D-733 (8) and (9)): members
// JavaScript's class has, an instance's on the prototype, a static
// accessor on the class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Base {
  v: number;
  constructor() {
    this.v = this.m();
  }
  // @ts-ignore
  abstract m(): number {
    return 1;
  }
  // @ts-ignore
  abstract get x(): number {
    return 4;
  }
}
class Below extends Base {
  m = (): number => 2;
  get x(): number {
    // @ts-ignore
    return super.x + 1;
  }
}
abstract class Counted {
  static v: number = 1;
  // @ts-ignore
  static abstract get x(): number {
    return Counted.v + 1;
  }
  // @ts-ignore
  static abstract set x(n: number) {
    Counted.v = n;
  }
  // @ts-ignore
  static abstract get only(): string {
    return "o";
  }
}
class Kept extends Counted {}
function main(): number {
  const below = new Below();
  check(below.v === 1, 1);
  check(below.m() === 2, 2);
  check(below.x === 5, 3);
  check(Counted.x === 2, 4);
  Kept.x = 5;
  check(Counted.x === 6 && Kept.x === 6, 5);
  Counted.x += 1;
  check(Counted.v === 7, 6);
  check(Counted.only === "o" && Kept.only === "o", 7);
  return failed;
}
