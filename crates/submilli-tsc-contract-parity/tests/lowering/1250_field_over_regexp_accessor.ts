// result: 0
// A field over an accessor of `RegExp`, which the global scope renders as an
// interface's property (INT-132 (d), I-637): the instance's own property over
// the prototype's accessor, read, written, through the base's type and inside
// a method.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class R extends RegExp {
  source = "x";
  inside(): string {
    return this.source;
  }
  above(): string {
    return super.source;
  }
  store(value: string): void {
    this.source = value;
  }
}
class Below extends R {}
function through(value: RegExp): string {
  return value.source;
}
function main(): number {
  const own = new R("a.b", "g");
  check(own.above() === "a.b", 1);
  check(own.test("a-b"), 2);
  check(Object.keys(own).join() === "source", 3);
  check(own.source === "x", 4);
  check(through(own) === "x", 5);
  check(own.inside() === "x", 6);
  own.source = "y";
  check(own.source === "y" && through(own) === "y", 7);
  own.store("x");
  check(own.source === "x" && own.inside() === "x", 8);
  check(new Below("a.b", "g").source === "x", 9);
  return failed;
}
