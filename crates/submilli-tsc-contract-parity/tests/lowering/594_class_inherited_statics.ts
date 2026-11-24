// result: 0
// console: 2
// Statics a subclass inherits (INT-063): a static field and a static
// method of a base read and called through the subclass
// (`inherited_static_receivers`), a write of the base's static seen
// through the subclass, a static two levels up, and the subclass's own
// statics beside them; a subclass's static field whose initializer reads
// an inherited static.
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
  static count: number = 1;
  static make(n: number): number {
    return n + Base.count;
  }
}
class Mid extends Base {
  static extra: number = Mid.count + 1;
}
class Leaf extends Mid {
  static own(): number {
    return Leaf.make(10) + Leaf.extra;
  }
}
function main(): number {
  console.log(Mid.extra);
  check(Mid.count === 1, 1);
  check(Mid.make(1) === 2, 2);
  check(Leaf.count === 1 && Leaf.make(2) === 3, 3);
  Base.count = 5;
  check(Mid.count === 5 && Leaf.count === 5, 4);
  check(Leaf.make(1) === 6, 5);
  check(Leaf.own() === 15 + 2, 6);
  check(Leaf.extra === 2, 7);
  return failed;
}
