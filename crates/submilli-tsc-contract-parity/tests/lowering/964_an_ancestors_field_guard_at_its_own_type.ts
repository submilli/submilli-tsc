// result: true
// A field redeclared at a narrower type down a chain of classes (INT-009,
// upstream's fixture `classes/field_narrowing_guard_ancestor_view.ts`):
// each class's guard of the field tests the type that class declares it
// at, as upstream's `record_runtime_class_fields` reads it, so `Middle`'s
// view admits an `Animal` that `Root`'s setter wrote, though `Child`
// declares the field at `Dog | null`. JavaScript tests nothing, and
// `read` gives the `Animal`.
class Animal {}
class Dog extends Animal {}
class Root {
  value: unknown = null;
  set(value: unknown): void {
    this.value = value;
  }
}
class Middle extends Root {
  value: Animal | null = null;
  read(): Animal | null {
    return this.value;
  }
}
class Child extends Middle {
  value: Dog | null = null;
}
function main(): boolean {
  const child = new Child();
  child.set(new Animal());
  return child.read() instanceof Animal;
}
