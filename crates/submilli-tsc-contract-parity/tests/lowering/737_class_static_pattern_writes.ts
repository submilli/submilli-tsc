// result: 0
// A pattern's or a loop's write, through `this` of a static member's copy,
// of a static the class it runs on redeclares (INT-074, I-356): checked by
// the value the element writes or the loop iterates, which the narrower
// field takes; an object pattern, a default, a nested pattern and a
// `for…in`'s keys.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  static v: number | string = 1;
  static arrays(): void {
    [this.v] = [7];
  }
  static objects(): void {
    ({ k: this.v } = { k: 8 });
  }
  static defaults(): void {
    [this.v = 3] = [];
  }
  static nested(): void {
    [[this.v]] = [[9]];
  }
  static loops(): void {
    for (this.v of [4, 5]) {
      B.seen += 1;
    }
  }
  static seen: number = 0;
  static k: string | number = 1;
  static keys(): void {
    for (this.k in { a: 1, b: 2 }) {
      B.seen += 10;
    }
  }
}
class D extends B {
  static v: number = 2;
  static k: string = "d";
}
function main(): number {
  D.arrays();
  check(D.v === 7 && B.v === 1, 1);
  D.objects();
  check(D.v === 8, 2);
  D.defaults();
  check(D.v === 3, 3);
  D.nested();
  check(D.v === 9, 4);
  D.loops();
  check(D.v === 5 && B.seen === 2 && B.v === 1, 5);
  D.keys();
  check(D.k === "b" && B.k === 1 && B.seen === 22, 6);
  return failed;
}
