// result: 0
// console: block 1
// console: block 2
// Static blocks (INT-066): each runs where the class is declared, among
// its static fields' initializers in the order of the source, with its
// own scope; `this` of a static block or of a static field's initializer
// is the class (`this.s`, `this.m()`), of a subclass too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let order = "";
class Config {
  static a: number = 1;
  static b: number = 0;
  static {
    order += "1";
    const twice = Config.a * 2;
    Config.b = twice + this.a;
    console.log("block", this.a);
  }
  static c: number = this.b + 10;
  static d: string = this.describe();
  static describe(): string {
    return "d" + Config.c;
  }
  static {
    order += "2";
    let local = 5;
    this.a = local;
    console.log("block", 2);
  }
  static e: number = (() => this.a + 1)();
}
class More extends Config {
  static f: number = this.c + this.a;
  static {
    More.f += 1;
  }
}
check(order === "12", 0);
function main(): number {
  check(Config.b === 3, 1);
  check(Config.c === 13, 2);
  check(Config.d === "d13", 3);
  check(Config.a === 5 && Config.e === 6, 4);
  check(More.f === 19, 5);
  return failed;
}
