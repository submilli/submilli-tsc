// throws: TypeError
// A class inside a cast's target is tested by its `instanceof` too: an
// object of its shape there fails the cast (D-667, O-40).
class Shape { constructor(readonly sides: number) {} }
function nested(u: unknown): number { return (u as { s: Shape }).s.sides; }
function main(): void {
  nested({ s: { sides: 3 } });
}
