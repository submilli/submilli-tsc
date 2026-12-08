// result: b
// A generic ancestor's field that a class below redeclares at a narrower
// type (INT-009, beside `964`): the ancestor's guard tests the type it
// declares the field at with the chain's bindings (`string | null`), as
// upstream's `record_runtime_class_fields` reads it, so `Mid`'s view admits
// the `"b"` that `Base`'s setter wrote, though `Leaf` declares the field at
// `"a" | null`. JavaScript tests nothing, and `read` gives `"b"`.
class Base {
  v: unknown = null;
  set(x: unknown): void {
    this.v = x;
  }
}
class Mid<T> extends Base {
  v: T | null = null;
  read(): T | null {
    return this.v;
  }
}
class Leaf extends Mid<string> {
  v: "a" | null = null;
}
function main(): string {
  const leaf = new Leaf();
  leaf.set("b");
  return `${leaf.read()}`;
}
