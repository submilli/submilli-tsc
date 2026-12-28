// result: 2px,!,2.5px,!,-1e3px,!, / a-,b-q,!,z,null,!, / 1undefined6834! / 2! / q! / undefinedb! / abobject!!ac / 2! / t1! / objectobjectobjectobjectobjectobjectobjectfunctionobject!!!!!! / a!2a4 / undefinedundefinedfunctionTETE
// An instance field that narrows the inherited one to a template literal, a
// bigint literal, `object` or an intersection: a read of a value it does not
// admit throws (O-163). INT-131 (I-574, I-578).

class TemplateOfNumberB { v: string = "b"; put(s: string): void { this.v = s; } }
class TemplateOfNumberN extends TemplateOfNumberB { v: `${number}px` = "1px"; }
function templateOfNumberRuns(): string { const n = new TemplateOfNumberN(); let o = ""; for (const s of ["2px", "x2px", "2.5px", "px", "-1e3px", "2pxx"]) { n.put(s); try { o += n.v + ","; } catch (e) { o += "!,"; } } return o; }

class TemplateOfUnionB { v: string | null = "b"; put(s: string | null): void { this.v = s; } }
class TemplateOfUnionN extends TemplateOfUnionB { v: `${"a" | "b"}-${string}` | "z" | null = "z"; }
function templateOfUnionRuns(): string { const n = new TemplateOfUnionN(); let o = ""; for (const s of ["a-", "b-q", "c-q", "z", null, "zz"]) { n.put(s); try { o += n.v + ","; } catch (e) { o += "!,"; } } return o; }

interface OfMethodsR { run(): number }
interface OfMethodsS { n?: number }
class OfMethodsI { run(): number { return 6; } get n(): number { return 8; } }
class OfMethodsB { v: unknown = 0; put(s: unknown): void { this.v = s; } }
class OfMethodsN extends OfMethodsB { v: OfMethodsR & OfMethodsS = { run: () => 1 }; }
function ofMethodsRuns(): string { const n = new OfMethodsN(); let o = "" + n.v.run() + n.v.n; n.put(new OfMethodsI()); o += "" + n.v.run() + n.v.n; n.put({ run: () => 3, n: 4 }); o += "" + n.v.run() + n.v.n; n.put({ n: 4 }); try { return o + n.v.run(); } catch (e) { return o + "!"; } }

class WithAnIndexB { v: unknown = 0; put(s: unknown): void { this.v = s; } }
class WithAnIndexN extends WithAnIndexB { v: { [k: string]: number } & { a: number } = { a: 1 }; }
function withAnIndexRuns(): string { const n = new WithAnIndexN(); n.put({ a: 1, b: 2 }); let o = "" + (n.v["b"] ?? 0); n.put({ a: 1, b: "s" }); try { return o + n.v.a; } catch (e) { return o + "!"; } }

class OfUnionsB { v: unknown = 0; put(s: unknown): void { this.v = s; } }
class OfUnionsN extends OfUnionsB { v: ({ k: "a"; x: number } | { k: "b"; y: string }) & { z: number } = { k: "a", x: 1, z: 2 }; }
function ofUnionsRuns(): string { const n = new OfUnionsN(); n.put({ k: "b", y: "q", z: 3 }); const v = n.v; let o = v.k === "b" ? v.y : "" + v.x; n.put({ k: "b", x: 4, z: 3 }); try { return o + n.v.z; } catch (e) { return o + "!"; } }

class OptionalB { v?: unknown; put(s: unknown): void { this.v = s; } }
class OptionalN extends OptionalB { override v?: { a: number } & { b: string } = undefined; }
function optionalRuns(): string { const n = new OptionalN(); let o = String(n.v); n.put({ a: 1, b: "b" }); o += n.v?.b; n.put({ a: 1 }); try { return o + n.v?.b; } catch (e) { return o + "!"; } }

class InATupleB { v: unknown = 0; put(s: unknown): void { this.v = s; } }
class InATupleN extends InATupleB { v: [`a${string}`, object?] = ["a"]; }
function inATupleRuns(): string { const n = new InATupleN(); n.put(["ab", {}]); let o = "" + n.v[0] + typeof n.v[1]; for (const w of [["b"], ["a", 1], ["ac"]]) { n.put(w); try { o += n.v[0]; } catch (e) { o += "!"; } } return o; }

class TemplateKeysB { v: unknown = 0; put(s: unknown): void { this.v = s; } }
class TemplateKeysN extends TemplateKeysB { v: { [k: `a${string}`]: number } = { ab: 1 }; }
function templateKeysRuns(): string { const n = new TemplateKeysN(); n.put({ ac: 2, q: "s" }); let o = "" + (n.v["ac"] ?? 0); n.put({ ac: "s" }); try { return o + n.v["ac"]; } catch (e) { return o + "!"; } }

class InAGenericClassB<T> { v: T | number = 0; put(s: T | number): void { this.v = s; } }
class InAGenericClassN<T extends object> extends InAGenericClassB<T> { v: T & { t: string }; constructor(v: T & { t: string }) { super(); this.v = v; } }
function inAGenericClassRuns(): string { const n = new InAGenericClassN<{ a: number }>({ a: 1, t: "t" }); let o = n.v.t + n.v.a; n.put({ a: 1 }); try { return o + n.v.t; } catch (e) { return o + "!"; } }

class OfAnyObjectK { k = 1; }
class OfAnyObjectB { v: unknown = 0; put(x: unknown): void { this.v = x; } }
class OfAnyObjectN extends OfAnyObjectB { v: object = {}; }
function ofAnyObjectRuns(): string { const n = new OfAnyObjectN(); let o = ""; const all: unknown[] = [new OfAnyObjectK(), new Map<string, number>(), new Set<number>(), [1], new Uint8Array(2), /a/, new Error("x"), () => 1, {}]; for (const x of all) { n.put(x); o += typeof n.v; } for (const x of [1, "s", true, null, undefined, 3n]) { n.put(x); try { o += typeof n.v; } catch (e) { o += "!"; } } return o; }

type OfAFunctionOrAnArrayHandler = ((e: string) => string) & { once?: boolean };
type OfAFunctionOrAnArrayList = number[] & { tag?: string };
type OfAFunctionOrAnArrayTwo = [number, string] & { tag?: string };
class OfAFunctionOrAnArrayB { v: unknown = 0; }
class OfAFunctionOrAnArrayH extends OfAFunctionOrAnArrayB { v: OfAFunctionOrAnArrayHandler = (e) => e + "!"; }
class OfAFunctionOrAnArrayL extends OfAFunctionOrAnArrayB { v: OfAFunctionOrAnArrayList = [1, 2]; }
class OfAFunctionOrAnArrayT extends OfAFunctionOrAnArrayB { v: { m: OfAFunctionOrAnArrayTwo | null } = { m: [1, "a"] }; }
class OfAFunctionOrAnArrayM extends OfAFunctionOrAnArrayB { v: { o: object; m: Map<string | null, number> } = { o: {}, m: new Map<string | null, number>([[null, 4]]) }; }
function ofAFunctionOrAnArrayRuns(): string { return new OfAFunctionOrAnArrayH().v("a") + new OfAFunctionOrAnArrayL().v.length + String(new OfAFunctionOrAnArrayT().v.m?.[1]) + String(new OfAFunctionOrAnArrayM().v.m.get(null)); }

interface OfAnOptionalMethodI { a: number; m?(): number }
class OfAnOptionalMethodK { a = 2; m(): number { return 3; } }
class OfAnOptionalMethodB { v: unknown = 0; put(x: unknown): void { this.v = x; } }
class OfAnOptionalMethodN extends OfAnOptionalMethodB { v: { o: object; i: OfAnOptionalMethodI } = { o: {}, i: { a: 1 } }; }
class OfAnOptionalMethodQ extends OfAnOptionalMethodB { v: OfAnOptionalMethodI = { a: 1 }; }
function ofAnOptionalMethodR(x: unknown): string { const q = new OfAnOptionalMethodQ(); q.put(x); try { return typeof q.v.m; } catch (e) { return e instanceof TypeError ? "TE" : "?"; } }
function ofAnOptionalMethodRuns(): string { return typeof new OfAnOptionalMethodN().v.i.m + ofAnOptionalMethodR({ a: 1 }) + ofAnOptionalMethodR(new OfAnOptionalMethodK()) + ofAnOptionalMethodR({ a: 1, m: 5 }) + ofAnOptionalMethodR({}); }

function main(): string {
  return [
    templateOfNumberRuns(), templateOfUnionRuns(), ofMethodsRuns(),
    withAnIndexRuns(), ofUnionsRuns(), optionalRuns(), inATupleRuns(),
    templateKeysRuns(), inAGenericClassRuns(), ofAnyObjectRuns(),
    ofAFunctionOrAnArrayRuns(), ofAnOptionalMethodRuns(),
  ].join(" / ");
}
