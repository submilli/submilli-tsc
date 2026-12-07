// throws: TypeError
// A private static read through `this` of a static method called through a
// subclass (INT-130): JavaScript throws a `TypeError`, as the subclass has
// no private static of its own of the name.
class S {
  static #made = 3;
  static count(): number {
    return this.#made;
  }
}
class T extends S {}
function main(): number {
  return S.count() + T.count();
}
