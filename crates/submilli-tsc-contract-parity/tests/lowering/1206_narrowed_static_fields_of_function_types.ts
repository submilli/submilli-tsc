// result: 12 / 12 / 72 / 52 / 53 / 32 / 12 / 12 / wq / TEobjectobject / objectTE
// A static field that narrows the inherited one to a function type, or to an
// interface of methods, read before its own initializer has run: the
// inherited value answers, or throws where it is no value of the type
// (O-163). INT-131 (I-581).

class OfAFunctionB { static s: (() => number) | number = () => 1; }
class OfAFunctionD extends OfAFunctionB { static x: number = OfAFunctionD.k(); static s: () => number = () => 2; static k(): number { const f = OfAFunctionD.s; return f(); } }
function ofAFunctionRuns(): string { return String(OfAFunctionD.x * 10 + OfAFunctionD.s()); }

interface OfAnInterfaceRunner { run(): number }
class OfAnInterfaceB { static s: OfAnInterfaceRunner | number = { run: () => 1 }; }
class OfAnInterfaceD extends OfAnInterfaceB { static x: number = OfAnInterfaceD.k(); static s: OfAnInterfaceRunner = { run: () => 2 }; static k(): number { const f = OfAnInterfaceD.s; return f.run(); } }
function ofAnInterfaceRuns(): string { return String(OfAnInterfaceD.x * 10 + OfAnInterfaceD.s.run()); }

interface OfAnInstanceRunner { run(): number }
class OfAnInstanceI implements OfAnInstanceRunner { run(): number { return 7; } }
class OfAnInstanceB { static s: OfAnInstanceRunner | number = new OfAnInstanceI(); }
class OfAnInstanceD extends OfAnInstanceB { static x: number = OfAnInstanceD.k(); static s: OfAnInstanceRunner = { run: () => 2 }; static k(): number { const f = OfAnInstanceD.s; return f.run(); } }
function ofAnInstanceRuns(): string { return String(OfAnInstanceD.x * 10 + OfAnInstanceD.s.run()); }

class CalledAtOnceB { static s: ((a: number) => number) | number = (a: number) => a; }
class CalledAtOnceD extends CalledAtOnceB { static x: number = CalledAtOnceD.k(); static s: (a: number) => number = (a: number) => a + 1; static k(): number { return CalledAtOnceD.s(5); } }
function calledAtOnceRuns(): string { return String(CalledAtOnceD.x * 10 + CalledAtOnceD.s(1)); }

class OfFewerParametersB { static s: ((a: number, b: number) => number) | number = (a: number) => a; }
class OfFewerParametersD extends OfFewerParametersB { static x: number = OfFewerParametersD.k(); static s: (a: number, b: number) => number = (a: number, b: number) => a + b; static k(): number { return OfFewerParametersD.s(5, 1); } }
function ofFewerParametersRuns(): string { return String(OfFewerParametersD.x * 10 + OfFewerParametersD.s(1, 2)); }

class OfAnObjectB { static s: { f: () => number } | number = { f: () => 3 }; }
class OfAnObjectD extends OfAnObjectB { static x: number = OfAnObjectD.k(); static s: { f: () => number } = { f: () => 2 }; static k(): number { return OfAnObjectD.s.f(); } }
function ofAnObjectRuns(): string { return String(OfAnObjectD.x * 10 + OfAnObjectD.s.f()); }

class OfAnArrayB { static s: (() => number)[] | number = [() => 1]; }
class OfAnArrayD extends OfAnArrayB { static x: number = OfAnArrayD.k(); static s: (() => number)[] = [() => 2]; static k(): number { let n = 0; for (const f of OfAnArrayD.s) n += f(); return n; } }
function ofAnArrayRuns(): string { let n = OfAnArrayD.x * 10; for (const f of OfAnArrayD.s) n += f(); return String(n); }

class OfABigIntB { static s: bigint = 1n; }
class OfABigIntD extends OfABigIntB { static x: string = OfABigIntD.k(); static s: 1n | 2n = 2n; static k(): string { try { return String(OfABigIntD.s); } catch (e) { return String(e); } } }
function ofABigIntRuns(): string { return OfABigIntD.x + String(OfABigIntD.s); }

interface OfAnIntersectionP { p: number }
interface OfAnIntersectionQ { q(): string }
const ofAnIntersectionW = { p: 1, q: (): string => "w" };
class OfAnIntersectionB { static s: OfAnIntersectionP = ofAnIntersectionW; }
class OfAnIntersectionD extends OfAnIntersectionB { static x: string = OfAnIntersectionD.k(); static s: OfAnIntersectionP & OfAnIntersectionQ = { p: 1, q: () => "q" }; static k(): string { try { return OfAnIntersectionD.s.q(); } catch (e) { return String(e); } } }
function ofAnIntersectionRuns(): string { return OfAnIntersectionD.x + OfAnIntersectionD.s.q(); }

class OfAClassS { a = 1; }
class OfAClassT extends OfAClassS { b = 2; }
class OfAClassB { static s: unknown = { a: 1, b: 2 }; }
class OfAClassD extends OfAClassB { static x: string = OfAClassD.k(); static s: OfAClassS & { b: number } = new OfAClassT(); static k(): string { try { return typeof OfAClassD.s; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } } }
class OfAClassB2 { static s: unknown = new OfAClassT(); }
class OfAClassD2 extends OfAClassB2 { static x: string = OfAClassD2.k(); static s: OfAClassS & { b: number } = new OfAClassT(); static k(): string { try { return typeof OfAClassD2.s; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } } }
function ofAClassRuns(): string { return OfAClassD.x + OfAClassD2.x + typeof OfAClassD.s; }

class OfTwoOfOneShapeS { a = 1; }
class OfTwoOfOneShapeV { a = 1; }
type OfTwoOfOneShapeSV = (OfTwoOfOneShapeS | OfTwoOfOneShapeV) & { b: number };
const ofTwoOfOneShapeFirst = Object.assign(new OfTwoOfOneShapeV(), { b: 1 });
class OfTwoOfOneShapeB { static s: unknown = ofTwoOfOneShapeFirst; }
class OfTwoOfOneShapeD extends OfTwoOfOneShapeB { static x: string = OfTwoOfOneShapeD.k(); static s: OfTwoOfOneShapeSV = ofTwoOfOneShapeFirst; static k(): string { try { return typeof OfTwoOfOneShapeD.s; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } } }
class OfTwoOfOneShapeB2 { static s: unknown = { a: 1, b: 1 }; }
class OfTwoOfOneShapeD2 extends OfTwoOfOneShapeB2 { static x: string = OfTwoOfOneShapeD2.k(); static s: OfTwoOfOneShapeSV = ofTwoOfOneShapeFirst; static k(): string { try { return typeof OfTwoOfOneShapeD2.s; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } } }
function ofTwoOfOneShapeRuns(): string { return OfTwoOfOneShapeD.x + OfTwoOfOneShapeD2.x; }

function main(): string {
  return [
    ofAFunctionRuns(), ofAnInterfaceRuns(), ofAnInstanceRuns(),
    calledAtOnceRuns(), ofFewerParametersRuns(), ofAnObjectRuns(),
    ofAnArrayRuns(), ofABigIntRuns(), ofAnIntersectionRuns(), ofAClassRuns(),
    ofTwoOfOneShapeRuns(),
  ].join(" / ");
}
