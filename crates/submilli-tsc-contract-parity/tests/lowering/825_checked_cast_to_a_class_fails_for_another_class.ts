// throws: TypeError
// console: before
// An instance of another class fails a checked cast to a class: the
// cast's test runs where the cast is, before its member's read.
class Shape { constructor(readonly sides: number) {} }
class Other { constructor(readonly sides: number) {} }
function sides(u: unknown): number { return (u as Shape).sides; }
function main(): number {
  console.log("before");
  const n = sides(new Other(5));
  console.log("after");
  return n;
}
