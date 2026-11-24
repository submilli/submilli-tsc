// result: 0
// A class's static fields and methods (INT-024, D-414): initialized in the
// order of the source where the class is declared, before the statements
// after it; a static initializer that uses the class and an earlier
// static; written through the class's name; static methods called through
// it, from outside and from the class's members.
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
function note(text: string, value: number): number {
  order = order + text;
  return value;
}
const before = note("before,", 1);
class Ids {
  static next: number = note("next,", 100);
  static readonly base: number = Ids.next + note("base,", 1);
  static made: number = 0;
  readonly id: number;
  constructor() {
    this.id = Ids.take();
  }
  static take(): number {
    Ids.made += 1;
    const id = Ids.next;
    Ids.next = Ids.next + 1;
    return id;
  }
  static reset(to: number): void {
    Ids.next = to;
  }
}
const after = note("after,", Ids.base);
function main(): number {
  check(order === "before,next,base,after," && before === 1 && after === 101, 1);
  const a = new Ids();
  const b = new Ids();
  check(a.id === 100 && b.id === 101 && Ids.made === 2, 2);
  Ids.reset(7);
  check(new Ids().id === 7 && Ids.next === 8, 3);
  Ids.next += 2;
  Ids.made++;
  check(Ids.next === 10 && Ids.made === 4 && Ids.base === 101, 4);
  return failed;
}
