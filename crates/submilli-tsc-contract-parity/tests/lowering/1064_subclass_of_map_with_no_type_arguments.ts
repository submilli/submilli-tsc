// result: 2|1|true
// `class C extends Map {}` and `extends Set {}` with no type arguments (row
// `map-set-type-argument-defaults`, SUB-2653, I-632: the prelude's classes
// had no defaults until `e319ffe7`, INT-150's re-pin).
class C extends Map {}
class D extends Set {}
function main(): string {
  const c = new C();
  c.set("a", 1);
  c.set(2, "b");
  const d = new D();
  d.add("x");
  return [c.size, d.size, c.get("a") === 1].join("|");
}
