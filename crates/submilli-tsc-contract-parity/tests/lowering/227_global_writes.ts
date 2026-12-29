// result: 0
// Writes of a property of an interface of the global scope (INT-030):
// `AssignField`, which the back end writes through the setter; and of a
// member every value has, the object's own property. (PRF-024, D-949)
// method-slot-write: an assignment of that method is rejected since;
// `Object.assign` writes the object's own property alike.
// (PRF-158) method-write-by-call: the source is held as an `object`,
// whose type names no method.
function custom(): string {
  return "custom";
}
function main(): number {
  const xs = [1, 2, 3];
  xs.length = 2;
  if (xs.length !== 2) return 1;
  xs["length"] = 1;
  if (xs.length !== 1) return 2;
  const re = new RegExp("a", "g");
  if (!re.test("ba")) return 3;
  re.lastIndex = 0;
  if (!re.test("ba")) return 4;
  const u = new Uint8Array(3);
  u[1] = 300;
  if (u[1] !== 44) return 5;
  const o: { a: number } = { a: 1 };
  Object.assign(o, { toString: custom } as object);
  if (o.toString() !== "custom") return 6;
  return 0;
}
