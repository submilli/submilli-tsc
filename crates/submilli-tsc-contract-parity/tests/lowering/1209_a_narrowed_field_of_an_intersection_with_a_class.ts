// result: TETEobject / objectobjectTE
// An instance field that narrows the inherited one to an intersection of a
// class with other data: a read of an object that is no instance of the
// class throws (O-163). INT-131 (I-1436).

class OfAClassS { a = 1; }
class OfAClassT extends OfAClassS { b = 2; }
class OfAClassB { v: unknown = 0; put(x: unknown): void { this.v = x; } }
class OfAClassN extends OfAClassB { v: OfAClassS & { b: number } = new OfAClassT(); }
function ofAClass(x: unknown): string { const n = new OfAClassN(); n.put(x); try { return typeof n.v; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function ofAClassRuns(): string { return ofAClass({ a: 1, b: 2 }) + ofAClass(new OfAClassS()) + ofAClass(new OfAClassT()); }

class OfTwoOfOneShapeS { a = 1; }
class OfTwoOfOneShapeV { a = 1; }
type OfTwoOfOneShapeSV = (OfTwoOfOneShapeS | OfTwoOfOneShapeV) & { b: number };
class OfTwoOfOneShapeB { v: unknown = 0; put(x: unknown): void { this.v = x; } }
class OfTwoOfOneShapeN extends OfTwoOfOneShapeB { v: OfTwoOfOneShapeSV = Object.assign(new OfTwoOfOneShapeV(), { b: 1 }); }
function ofTwoOfOneShapeR(x: unknown): string { const n = new OfTwoOfOneShapeN(); n.put(x); try { return typeof n.v; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function ofTwoOfOneShapeRuns(): string { return typeof new OfTwoOfOneShapeN().v + ofTwoOfOneShapeR(Object.assign(new OfTwoOfOneShapeS(), { b: 1 })) + ofTwoOfOneShapeR({ a: 1, b: 1 }); }

function main(): string {
  return [
    ofAClassRuns(), ofTwoOfOneShapeRuns(),
  ].join(" / ");
}
