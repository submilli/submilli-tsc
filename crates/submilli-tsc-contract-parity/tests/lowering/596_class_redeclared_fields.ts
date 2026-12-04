// result: 0
// A field a subclass redeclares at a narrower type (INT-063): the two
// declarations share one property, whose read is checked (row
// `field-redeclaration-narrowing`, O-163); here every write keeps the
// subclass's type: a type without `null`, a literal type of a union, an
// object type of fewer members, an array of a narrower element, a
// redeclaration at the same type, and a chain of two narrowings.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Wide {
  a: number;
  b?: string;
}
class Base {
  value: string | null = null;
  kind: "x" | "y" = "x";
  shape: Wide | number = 0;
  list: (number | string)[] = [];
  same: number = 1;
  deep: number | string | null = null;
}
class Narrow extends Base {
  value: string = "n";
  kind: "y" = "y";
  shape: Wide = { a: 1 };
  list: number[] = [1, 2];
  same: number = 2;
  deep: number | string = "s";
}
class Narrower extends Narrow {
  deep: number = 3;
}
function viaBase(b: Base): string {
  return String(b.value) + b.kind + b.same;
}
function main(): number {
  const n = new Narrow();
  check(n.value.length === 1, 1);
  check(n.kind === "y", 2);
  check(n.shape.a === 1, 3);
  check(n.list[1] === 2, 4);
  check(n.same === 2, 5);
  check(viaBase(n) === "ny2", 6);
  const b: Base = n;
  b.value = "longer";
  check(n.value.length === 6, 7);
  b.shape = { a: 5, b: "t" };
  check(n.shape.a === 5, 8);
  const r = new Narrower();
  check(r.deep === 3 && r.deep + 1 === 4, 9);
  const asNarrow: Narrow = r;
  asNarrow.deep = 7;
  check(r.deep === 7, 10);
  return failed;
}
