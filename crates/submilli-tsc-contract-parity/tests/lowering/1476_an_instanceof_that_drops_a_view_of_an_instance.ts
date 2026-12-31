// result: Bs,TypeError,1
// TypeScript narrows a `Readonly<T> | Box<string>` by `instanceof Box` to
// `Box<string>`, though a value of the view is an instance too (I-3329, row
// `instanceof-drops-view`, proposed): the read of a number at `string`, which
// TypeScript does not see, throws. Without the condition both are read.
class Box<V> {
  constructor(readonly v: V) {}
}
function tested<T extends Box<number>>(m: Readonly<T> | Box<string>): string {
  if (m instanceof Box) {
    return `B${m.v}`;
  }
  return "-";
}
function read<T extends Box<number>>(m: Readonly<T> | Box<string>): string {
  return `${m.v}`;
}
function main(): string {
  let thrown = "none";
  try {
    thrown = tested<Box<number>>(new Box(1));
  } catch (e) {
    thrown = e instanceof TypeError ? "TypeError" : "other";
  }
  return [tested<Box<number>>(new Box("s")), thrown, read<Box<number>>(new Box(1))].join();
}
