// result: 0
// Fields a subclass redeclares at a narrower type (INT-063), written
// through the base's declaration with a value the subclass's type
// excludes: TypeScript types the subclass's reads at its own type, and
// JavaScript reads what the base wrote (the two declarations share one
// property; row `field-redeclaration-narrowing`, D-421): a `null` over
// `string`, a number over an object type, a string element over
// `number[]`, a literal over its narrower literal.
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
}
class Base {
  value: string | null = null;
  shape: Wide | number = 0;
  list: (number | string)[] = [];
  kind: "x" | "y" = "x";
  spoil(): void {
    this.value = null;
    this.shape = 5;
    this.list = ["s"];
    this.kind = "x";
  }
}
class Named extends Base {
  value: string = "n";
  shape: Wide = { a: 1 };
  list: number[] = [1];
  kind: "y" = "y";
}
function main(): number {
  const n = new Named();
  n.spoil();
  const s: string = n.value;
  check(String(s) === "null", 1);
  let threw = false;
  try {
    n.value.toUpperCase();
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(threw, 2);
  const w: Wide = n.shape;
  check(String(w) === "5" && String(n.shape.a) === "undefined", 3);
  const first: number = n.list[0];
  check(typeof first === "string", 4);
  const k: string = n.kind;
  check(k === "x", 5);
  return failed;
}
