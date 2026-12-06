// result: 0
// A field that implements an abstract setter in a class whose chain
// reaches a class the host makes the objects of (INT-071; I-635,
// SUB-2656): the instance's own property, which a write stores into, by
// the subclass's type, by the abstract class's, inside their methods, by
// a compound write and by an update; a parameter property the same.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
abstract class Tagged extends Map<string, number> {
  abstract get tag(): string;
  abstract set tag(x: string);
  abstract set count(x: number);
  rename(to: string): void {
    this.tag = to;
  }
}
class Named extends Tagged {
  tag: string = "n";
  count: number = 1;
  own(to: string): void {
    this.tag = to;
  }
}
abstract class Labelled extends Set<string> {
  abstract get label(): string;
  abstract set label(x: string);
}
class Given extends Labelled {
  constructor(public label: string) {
    super();
  }
}
function main(): number {
  const n = new Named();
  check(n.tag === "n", 1);
  n.tag = "a";
  check(n.tag === "a", 2);
  n.rename("b");
  check(n.tag === "b", 3);
  n.own("c");
  check(n.tag === "c", 4);
  const t: Tagged = n;
  t.tag = "d";
  check(n.tag === "d", 5);
  n.count += 2;
  n.count++;
  check(n.count === 4, 6);
  const g = new Given("g");
  g.label = "h";
  check(g.label === "h", 7);
  n.set("k", 1);
  check(n.size === 1 && n.get("k") === 1, 8);
  return failed;
}
