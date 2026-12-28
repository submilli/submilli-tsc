// result: 5x / 37 / 13TETE / TETETE / 33u333NTETETE / 51TE / k4TETE / 12TETE / 121 / TE / TE / TE / TE / 12TETE / objectTEnumberobjectTEobject / 1TE / 1TE / 1TE / 1TE / 1TE / 1TEuu / object,object,TE,object,object,object,object,TE,object,TE,object,TE / ok1TEok1oknTE
// A checked cast to an intersection of a class with other data, at the top
// and inside other types: an instance passes, an object of the same members
// does not (O-40). INT-131 (I-332).

class AnErrorsE2 extends Error { code = 5; }
function anErrors(e: unknown): string { return "" + (e as Error & { code: number }).code + (e as Error & { code: number }).message; }
function anErrorsRuns(): string { return anErrors(new AnErrorsE2("x")); }

class AMethodsShape { constructor(readonly sides: number) {} area(): number { return this.sides; } }
class AMethodsCoded extends AMethodsShape { code = 7; }
function aMethodsC(u: unknown): string { const s = u as AMethodsShape & { code: number }; return "" + s.area() + s.code; }
function aMethodsRuns(): string { return aMethodsC(new AMethodsCoded(3)); }

class AtTheTopN { n = 1; }
class AtTheTopM { m = 2; }
class AtTheTopO extends AtTheTopN { m = 3; }
function atTheTopC(u: unknown): string { const x = u as AtTheTopN & { m: number }; return "" + x.n + x.m; }
function atTheTopT(u: unknown): string { try { return atTheTopC(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function atTheTopRuns(): string { return atTheTopT(new AtTheTopO()) + atTheTopT({ n: 1, m: 2 }) + atTheTopT(new AtTheTopN()); }

class OfTwoClassesN { n = 1; }
class OfTwoClassesM { m = 2; }
function ofTwoClassesT(u: unknown): string { try { return "" + (u as OfTwoClassesN & OfTwoClassesM).n; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function ofTwoClassesRuns(): string { return ofTwoClassesT(new OfTwoClassesN()) + ofTwoClassesT(new OfTwoClassesM()) + ofTwoClassesT({ n: 1, m: 2 }); }

class NestedShape { constructor(readonly sides: number) {} }
class NestedCoded extends NestedShape { code = 7; }
type NestedA = { s: NestedShape & { code: number }; xs: (NestedShape & { code: number })[]; o?: NestedShape & { code: number } } | null;
function nestedC(u: unknown): string { const s = u as NestedA; if (s === null) { return "N"; } const h: NestedShape = s.s; const k: NestedShape = s.xs[0]!; const o: NestedShape | undefined = s.o; return "" + h.sides + k.sides + (o === undefined ? "u" : o.sides); }
function nestedT(u: unknown): string { try { return nestedC(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function nestedRuns(): string { const g = new NestedCoded(3); const l: { sides: number; code: number } = { sides: 4, code: 5 }; return nestedC({ s: g, xs: [g] }) + nestedC({ s: g, xs: [g], o: g }) + nestedC(null) + nestedT({ s: l, xs: [g] }) + nestedT({ s: g, xs: [g as { sides: number; code: number }, l] }) + nestedT({ s: g, xs: [g], o: l }); }

class InATupleP { a = 1; }
class InATupleQ extends InATupleP { b = 2; }
function inATupleC(u: unknown): string { const [n, p] = u as [number, InATupleP & { b: number }]; const q: InATupleP = p; return "" + n + q.a; }
function inATupleT(u: unknown): string { try { return inATupleC(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inATupleRuns(): string { return inATupleC([5, new InATupleQ()]) + inATupleT([5, { a: 1, b: 2 }]); }

class OfAGenericClassBox<T> { v: T; constructor(v: T) { this.v = v; } }
class OfAGenericClassBB extends OfAGenericClassBox<number> { k = "k"; }
function ofAGenericClassC(u: unknown): string { const b = u as OfAGenericClassBox<number> & { k: string }; return b.k + b.v; }
function ofAGenericClassT(u: unknown): string { try { return ofAGenericClassC(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function ofAGenericClassRuns(): string { return ofAGenericClassC(new OfAGenericClassBB(4)) + ofAGenericClassT(new OfAGenericClassBox<number>(3)) + ofAGenericClassT({ v: 1, k: "s" }); }

interface WithAnInterfaceCoded { code: number }
class WithAnInterfaceS { a = 1; }
class WithAnInterfaceT extends WithAnInterfaceS implements WithAnInterfaceCoded { code = 2; }
function withAnInterfaceC(u: unknown): string { const b = u as WithAnInterfaceS & WithAnInterfaceCoded; return "" + b.a + b.code; }
function withAnInterfaceT(u: unknown): string { try { return withAnInterfaceC(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function withAnInterfaceRuns(): string { return withAnInterfaceC(new WithAnInterfaceT()) + withAnInterfaceT(new WithAnInterfaceS()) + withAnInterfaceT({ a: 1, code: 2 }); }

enum WithAnEnumE { A = 1, B }
class WithAnEnumS { a = 1; }
class WithAnEnumT extends WithAnEnumS { e = WithAnEnumE.B; }
function withAnEnumC(u: unknown): string { const b = u as { q: WithAnEnumE; s: WithAnEnumS & { e: WithAnEnumE } }; return "" + b.s.a + b.s.e + b.q; }
function withAnEnumRuns(): string { return withAnEnumC({ q: WithAnEnumE.A, s: new WithAnEnumT() }); }

class OfParsedTextS { a = 1; }
function ofParsedTextRuns(): string { try { const b: OfParsedTextS & { e: number } = JSON.parse('{"a":1,"e":2}'); return "" + b.a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }

class ByAliasS { a = 1; }
class ByAliasT extends ByAliasS { b = 2; }
type ByAliasX = ByAliasS & { b: number };
function byAliasC(u: unknown): ByAliasS { return u as ByAliasX; }
function byAliasRuns(): string { try { return "" + byAliasC(new ByAliasT()).a + byAliasC({ a: 1, b: 2 }).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }

class InAFieldS { a = 1; }
class InAFieldT extends InAFieldS { b = 2; }
interface InAFieldX { s: InAFieldS & { b: number } }
function inAFieldC(u: unknown): InAFieldS { return (u as InAFieldX).s; }
function inAFieldRuns(): string { try { return "" + inAFieldC({ s: new InAFieldT() }).a + inAFieldC({ s: { a: 1, b: 2 } }).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }

class WithATypeParameterS { a = 1; }
class WithATypeParameterT extends WithATypeParameterS { b = "x"; }
function withATypeParameterC<U extends { b: string }>(u: unknown): string { const v = u as WithATypeParameterS & U; return "" + v.a + v.b; }
function withATypeParameterRuns(): string { try { return withATypeParameterC<{ b: string }>(new WithATypeParameterT()) + withATypeParameterC<{ b: string }>({ a: 1, b: "2" }); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }

class WithThisS { a = 1; f(u: unknown): string { const v = u as this & { b: number }; return "" + v.a + v.b; } }
class WithThisT extends WithThisS { b = 2; }
function withThisT(u: unknown): string { try { return new WithThisS().f(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function withThisRuns(): string { return withThisT(new WithThisT()) + withThisT({ a: 1, b: 2 }) + withThisT(new WithThisS()); }

class InAUnionS { a = 1; }
class InAUnionT extends InAUnionS { b = 2; }
class InAUnionV { k = 1; }
function inAUnionC(u: unknown): string { const v = u as (InAUnionS & { b: number }) | (InAUnionV & { z: string }) | number | string[] | { q: 1 }; return typeof v; }
function inAUnionT(u: unknown): string { try { return inAUnionC(u); } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inAUnionRuns(): string { return inAUnionT(new InAUnionT()) + inAUnionT({ a: 1, b: 2 }) + inAUnionT(3) + inAUnionT(["a"]) + inAUnionT(new InAUnionV()) + inAUnionT({ q: 1 }); }

class InAMapS { a = 1; }
class InAMapT extends InAMapS { b = 2; }
function inAMapC(u: unknown): InAMapS { const v = u as Map<string, InAMapS & { b: number }>; return v.get("a")!; }
function inAMapT(u: unknown): string { try { return "" + inAMapC(u).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inAMapRuns(): string { return inAMapT(new Map<string, InAMapS>([["a", new InAMapT()]])) + inAMapT(new Map<string, { a: number; b: number }>([["a", { a: 1, b: 2 }]])); }

class InASetS { a = 1; }
class InASetT extends InASetS { b = 2; }
function inASetC(u: unknown): InASetS { const v = u as Set<InASetS & { b: number }>; for (const x of v) { return x; } return new InASetS(); }
function inASetT(u: unknown): string { try { return "" + inASetC(u).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inASetRuns(): string { return inASetT(new Set<InASetS>([new InASetT()])) + inASetT(new Set<{ a: number; b: number }>([{ a: 1, b: 2 }])); }

class InAClassS { a = 1; }
class InAClassT extends InAClassS { b = 2; }
class InAClassBox<V> { v: V; constructor(v: V) { this.v = v; } }
function inAClassC(u: unknown): InAClassS { const v = u as InAClassBox<InAClassS & { b: number }>; return v.v; }
function inAClassT(u: unknown): string { try { return "" + inAClassC(u).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inAClassRuns(): string { return inAClassT(new InAClassBox<InAClassS>(new InAClassT())) + inAClassT(new InAClassBox<{ a: number; b: number }>({ a: 1, b: 2 })); }

class InARecordS { a = 1; }
class InARecordT extends InARecordS { b = 2; }
function inARecordC(u: unknown): InARecordS { const v = u as { [k: string]: InARecordS & { b: number } }; return v["a"]!; }
function inARecordT(u: unknown): string { try { return "" + inARecordC(u).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inARecordRuns(): string { return inARecordT({ a: new InARecordT() }) + inARecordT({ a: { a: 1, b: 2 } }); }

class InAGenericInterfaceS { a = 1; }
class InAGenericInterfaceT extends InAGenericInterfaceS { b = 2; }
interface InAGenericInterfaceX<W> { s: W }
function inAGenericInterfaceC(u: unknown): InAGenericInterfaceS { return (u as InAGenericInterfaceX<InAGenericInterfaceS & { b: number }>).s; }
function inAGenericInterfaceT(u: unknown): string { try { return "" + inAGenericInterfaceC(u).a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inAGenericInterfaceRuns(): string { return inAGenericInterfaceT({ s: new InAGenericInterfaceT() }) + inAGenericInterfaceT({ s: { a: 1, b: 2 } }); }

class InAnOptionalMemberS { a = 1; }
class InAnOptionalMemberT extends InAnOptionalMemberS { b = 2; }
type InAnOptionalMemberX = InAnOptionalMemberS & { b: number };
type InAnOptionalMemberW = { x?: InAnOptionalMemberX };
function inAnOptionalMember(u: unknown): string { try { const x = (u as InAnOptionalMemberW).x; return x === undefined ? "u" : "" + x.a; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function inAnOptionalMemberRuns(): string { return inAnOptionalMember({ x: new InAnOptionalMemberT() }) + inAnOptionalMember({ x: { a: 1, b: 2 } }) + inAnOptionalMember({}) + inAnOptionalMember({ x: undefined }); }

class OfTwoOfOneShapeS { a = 1; }
class OfTwoOfOneShapeV { a = 1; }
type OfTwoOfOneShapeSV = (OfTwoOfOneShapeS | OfTwoOfOneShapeV) & { b: number };
type OfTwoOfOneShapeP = { a: number; b: number } | (OfTwoOfOneShapeS & { b: number });
type OfTwoOfOneShapeE = (TypeError & { code: number }) | (RangeError & { code: number });
function ofTwoOfOneShapeT(f: () => unknown): string { try { return typeof f(); } catch (ofTwoOfOneShapeE) { return ofTwoOfOneShapeE instanceof TypeError ? "TE" : "?"; } }
function ofTwoOfOneShapeRuns(): string {
  const ofTwoOfOneShapeS = (Object.assign(new OfTwoOfOneShapeS(), { b: 1 })) as unknown;
  const ofTwoOfOneShapeV = (Object.assign(new OfTwoOfOneShapeV(), { b: 1 })) as unknown;
  const ofTwoOfOneShapeP = { a: 1, b: 1 } as unknown;
  const ofTwoOfOneShapeE = (Object.assign(new RangeError("r"), { code: 1 })) as unknown;
  const ofTwoOfOneShapeQ = (Object.assign(new TypeError("r"), { code: 1 })) as unknown;
  return [ofTwoOfOneShapeT(() => ofTwoOfOneShapeS as OfTwoOfOneShapeSV), ofTwoOfOneShapeT(() => ofTwoOfOneShapeV as OfTwoOfOneShapeSV), ofTwoOfOneShapeT(() => ofTwoOfOneShapeP as OfTwoOfOneShapeSV), ofTwoOfOneShapeT(() => ofTwoOfOneShapeS as OfTwoOfOneShapeP), ofTwoOfOneShapeT(() => ofTwoOfOneShapeP as OfTwoOfOneShapeP), ofTwoOfOneShapeT(() => ofTwoOfOneShapeE as OfTwoOfOneShapeE), ofTwoOfOneShapeT(() => ofTwoOfOneShapeQ as OfTwoOfOneShapeE), ofTwoOfOneShapeT(() => ofTwoOfOneShapeS as OfTwoOfOneShapeE),
    ofTwoOfOneShapeT(() => ([ofTwoOfOneShapeS, ofTwoOfOneShapeV] as unknown) as OfTwoOfOneShapeSV[]), ofTwoOfOneShapeT(() => ([ofTwoOfOneShapeS, ofTwoOfOneShapeP] as unknown) as OfTwoOfOneShapeSV[]), ofTwoOfOneShapeT(() => ({ m: ofTwoOfOneShapeV } as unknown) as { m?: OfTwoOfOneShapeSV }), ofTwoOfOneShapeT(() => ({ m: ofTwoOfOneShapeP } as unknown) as { m?: OfTwoOfOneShapeSV })].join();
}

class OfARecursiveTypeNode0 { a = 1; }
type OfARecursiveTypeList = OfARecursiveTypeNode0 & { next?: OfARecursiveTypeList };
type OfARecursiveTypeTree = (OfARecursiveTypeNode0 & { kids: OfARecursiveTypeTree[] }) | null;
class OfARecursiveTypeKids extends OfARecursiveTypeNode0 { kids: OfARecursiveTypeKids[] = []; }
function ofARecursiveTypeList(u: unknown): string { try { return "ok" + (u as OfARecursiveTypeList).a; } catch { return "TE"; } }
function ofARecursiveTypeTree(u: unknown): string { try { const t = u as OfARecursiveTypeTree; return "ok" + (t?.kids.length ?? "n"); } catch { return "TE"; } }
function ofARecursiveTypeRuns(): string { const k = new OfARecursiveTypeKids(); k.kids.push(new OfARecursiveTypeKids()); return ofARecursiveTypeList(new OfARecursiveTypeNode0()) + ofARecursiveTypeList({ a: 1 }) + ofARecursiveTypeTree(k) + ofARecursiveTypeTree(null) + ofARecursiveTypeTree({ a: 1, kids: [] }); }

function main(): string {
  return [
    anErrorsRuns(), aMethodsRuns(), atTheTopRuns(), ofTwoClassesRuns(),
    nestedRuns(), inATupleRuns(), ofAGenericClassRuns(), withAnInterfaceRuns(),
    withAnEnumRuns(), ofParsedTextRuns(), byAliasRuns(), inAFieldRuns(),
    withATypeParameterRuns(), withThisRuns(), inAUnionRuns(), inAMapRuns(),
    inASetRuns(), inAClassRuns(), inARecordRuns(), inAGenericInterfaceRuns(),
    inAnOptionalMemberRuns(), ofTwoOfOneShapeRuns(), ofARecursiveTypeRuns(),
  ].join(" / ");
}
