// result: 0
// Fields a subclass redeclares at a narrower type (INT-063), written
// through the base's declaration with a value the subclass's type
// excludes: the two declarations share one property, and the operator's
// O-163 (row `field-redeclaration-narrowing`, INT-121) checks the
// subclass's read: a value its type excludes throws a `TypeError` naming
// the field (upstream's `FieldNarrowingCheck`), where TypeScript types
// the read at the subclass's type. A `null` over `string` (a presence
// test), a number over an interface, a string element over `number[]`,
// a literal over its narrower literal; the base's reads give the value.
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
function throwsNaming(read: () => unknown, field: string): boolean {
  try {
    read();
  } catch (e) {
    return (
      e instanceof TypeError &&
      e.message.startsWith("field `" + field + "` holds a value its declaration does not admit")
    );
  }
  return false;
}
function main(): number {
  const n = new Named();
  check(n.value === "n" && n.shape.a === 1 && n.list[0] === 1 && n.kind === "y", 1);
  n.spoil();
  check(
    throwsNaming(() => n.value, "value"),
    2,
  );
  check(
    throwsNaming(() => n.shape, "shape"),
    3,
  );
  check(
    throwsNaming(() => n.list, "list"),
    4,
  );
  check(
    throwsNaming(() => n.kind, "kind"),
    5,
  );
  const b: Base = n;
  check(b.value === null && b.shape === 5 && b.list[0] === "s" && b.kind === "x", 6);
  return failed;
}
