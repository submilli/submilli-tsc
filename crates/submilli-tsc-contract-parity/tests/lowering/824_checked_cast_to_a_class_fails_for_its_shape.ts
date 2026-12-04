// throws: TypeError
// A value of a class's shape that no `new` of the class made fails a
// checked cast to the class (the test is nominal, D-662), where
// TypeScript's unchecked cast accepts it (O-40).
class Shape { constructor(readonly sides: number) {} }
function sides(u: unknown): number { return (u as Shape).sides; }
function main(): number {
  return sides({ sides: 3 });
}
