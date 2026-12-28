// result: 1 / 1 / true1n / 11 / 1 / undefined / undefinedundefined / undefinedundefined / undefinedid / u / undefined / undefinedfunction / functionstring / undefinedundefined / n1 / n221 / k / k / n12 / nfunction / 91 / k / scqdq / nn / nb2 / ABCb3abc3--abcbcb3none4.05 / 3 / aabnoneqnoneccyae3
// A private member read of a union with an intersection of the class; a
// brand member of a primitive read by a generic key; an element of a
// primitive that may be an array. INT-131 (I-642, I-848, I-851).

class PrivateOfTwoA { #x = 1; k = 2; static g(o: (PrivateOfTwoA & { k: number }) | (PrivateOfTwoA & { j?: number })): number { return o.#x; } }
function privateOfTwoRuns(): string { return String(PrivateOfTwoA.g(new PrivateOfTwoA())); }

class PrivateMethodA { #x = 1; #m(): number { return this.#x; } static g(o: (PrivateMethodA & { k: number }) | PrivateMethodA): number { return o.#m(); } }
function privateMethodRuns(): string { return String(PrivateMethodA.g(new PrivateMethodA())); }

class PrivateTestA { #x = 1; static g(o: (PrivateTestA & { k: number }) | PrivateTestA | number): string { return typeof o === "object" ? String(#x in o) + o.#x : "n"; } }
function privateTestRuns(): string { return String(PrivateTestA.g(new PrivateTestA())) + PrivateTestA.g(3); }

class PrivateOfSubclassA { #x = 1; static g(o: (PrivateOfSubclassB & { k: number }) | PrivateOfSubclassA): number { return o.#x; } }
class PrivateOfSubclassB extends PrivateOfSubclassA { y = 2; }
function privateOfSubclassRuns(): string { return String(PrivateOfSubclassA.g(new PrivateOfSubclassB())) + PrivateOfSubclassA.g(new PrivateOfSubclassA()); }

class PrivateOfParameterA { #x = 1; static g<T extends PrivateOfParameterA>(o: (T & { k: number }) | PrivateOfParameterA): number { return o.#x; } }
function privateOfParameterRuns(): string { return String(PrivateOfParameterA.g(new PrivateOfParameterA())); }

type BrandByKeyId = string & { __brand: "id" };
function brandByKey<K extends "__brand">(x: BrandByKeyId, k: K): string { return String(x[k]); }
function brandByKeyRuns(): string { return brandByKey("a" as BrandByKeyId, "__brand"); }

type BrandOfNumberId = number & { __brand: "id" };
function brandOfNumber<K extends "__brand">(x: BrandOfNumberId, k: K): string { return String(x[k]) + typeof x[k]; }
function brandOfNumberRuns(): string { return brandOfNumber(4 as BrandOfNumberId, "__brand"); }

type BrandInAChainId = string & { __brand: "id" };
function brandInAChain<K extends "__brand">(x: BrandInAChainId | undefined, k: K): string { return String(x?.[k]); }
function brandInAChainRuns(): string { return brandInAChain("a" as BrandInAChainId, "__brand") + brandInAChain(undefined, "__brand"); }

type BrandOrFieldId = string & { __brand: "id" };
function brandOrField<K extends "__brand">(x: BrandOrFieldId | { __brand: "id" }, k: K): string { return String(x[k]); }
function brandOrFieldRuns(): string { return brandOrField("a" as BrandOrFieldId, "__brand") + brandOrField({ __brand: "id" }, "__brand"); }

type OptionalBrandId = string & { __brand?: "id" };
function optionalBrand<K extends "__brand">(x: OptionalBrandId, k: K): string { const v = x[k]; return v === undefined ? "u" : String(v); }
function optionalBrandRuns(): string { return optionalBrand("a", "__brand"); }

function arrayTag<K extends "tag">(x: string[] & { tag?: number }, k: K): string { return "" + x[k]; }
function arrayTagRuns(): string { return arrayTag(["a"], "tag"); }

type BrandOrMethodId = number & { __brand: "id" };
function brandOrMethod(x: BrandOrMethodId, k: "__brand" | "toFixed"): string { return typeof x[k]; }
function brandOrMethodRuns(): string { return brandOrMethod(4 as BrandOrMethodId, "__brand") + brandOrMethod(4 as BrandOrMethodId, "toFixed"); }

function methodOrField(x: number | { toFixed: string; toString(): string }, k: "toFixed" | "toString"): string { return typeof x[k]; }
function methodOrFieldRuns(): string { return methodOrField(4, "toFixed") + methodOrField({ toFixed: "a" }, "toFixed"); }

function arrayTagInAChain<K extends "tag">(x: (string[] & { tag?: number }) | undefined, k: K): string { return "" + x?.[k]; }
function arrayTagInAChainRuns(): string { return arrayTagInAChain(["a"], "tag") + arrayTagInAChain(undefined, "tag"); }

function indexOfPart(x: number | readonly string[]): string { if (Array.isArray(x)) { return String(x[0]); } return "n"; }
function indexOfPartRuns(): string { return String(indexOfPart(4)) + indexOfPart(["1", "2"]); }

function indexByNumber(x: number | readonly string[], i: number): string { if (Array.isArray(x)) { return String(x[i]) + x["length"] + x["0"]; } return "n"; }
function indexByNumberRuns(): string { return String(indexByNumber(4, 1)) + indexByNumber(["1", "2"], 1); }

function secondIndex(a: number & string[]): string { return String(a[0]) + a.length + a.join("-"); }
function secondIndexRuns(): string { return "k"; }

function patternOfPart(a: number & [string, string]): string { const { 0: v } = a; return v; }
function patternOfPartRuns(): string { return "k"; }

function restOfPart(x: number | readonly string[]): string { if (Array.isArray(x)) { const { 0: v, length } = x; return String(v) + length; } return "n"; }
function restOfPartRuns(): string { return String(restOfPart(4)) + restOfPart(["1", "2"]); }

function valueOfPart(x: string | readonly string[]): string { if (Array.isArray(x)) { return typeof x.concat; } return "n"; }
function valueOfPartRuns(): string { return valueOfPart("a") + valueOfPart(["b", "c"]); }

function callOfPart(x: string | readonly string[]): number { if (Array.isArray(x)) { return x.indexOf("2"); } return 9; }
function callOfPartRuns(): string { return String(callOfPart("abc")) + callOfPart(["1", "2"]); }

function bytesPart(x: string & Uint8Array): string { return "" + x.length + x[0] + x.at(0); }
function bytesPartRuns(): string { return "k"; }

function computedPattern(x: number | readonly string[], i: number): string { if (Array.isArray(x)) { const { [i]: v = "d", 7: w = "q" } = x; return "" + v + w; } return "s"; }
function computedPatternRuns(): string { return computedPattern(3, 1) + computedPattern(["b", "c"], 1) + computedPattern(["b", "c"], 5); }

function narrowedPart(x: string | number[]): string { if (typeof x === "string" && Array.isArray(x)) { return x.join() + x[0] + x.length; } return "n"; }
function narrowedPartRuns(): string { return narrowedPart("a") + narrowedPart([1]); }

function compoundKey(x: number | readonly string[], k: "length" | 0): string { if (Array.isArray(x)) { return "" + x[k]; } return "n"; }
function compoundKeyRuns(): string { return compoundKey(3, 0) + compoundKey(["b", "c"], 0) + compoundKey(["b", "c"], "length"); }

type BrandedWithATupleId = string & ["Id"];
type BrandedWithATupleRo = string & readonly ["Id"];
type BrandedWithATupleNum = number & ["Id"];
function brandedWithATupleId(x: BrandedWithATupleId): string { const { length } = x; return x.toUpperCase() + x.charAt(1) + x.length + (x?.trim() ?? "") + length + x.padStart(5, "-") + x["slice"](1); }
function brandedWithATupleRo(x: BrandedWithATupleRo | null): string { return x ? x.trim() + [...x].length : "none"; }
function brandedWithATupleNum(x: BrandedWithATupleNum): string { return x.toFixed(1) + (x + 1); }
function brandedWithATupleRuns(): string { return brandedWithATupleId(("abc" as unknown as string) as BrandedWithATupleId) + brandedWithATupleRo((" b " as unknown as string) as BrandedWithATupleRo) + brandedWithATupleRo(null) + brandedWithATupleNum((4 as unknown as number) as BrandedWithATupleNum); }

function narrowedElement(x: (number & (string | null)[]) | { a: 1 }): unknown { return typeof x === "number" ? (x[0] ? x[0] : 2) : 3; }
function narrowedElementRuns(): string { return String(narrowedElement({ a: 1 })); }

type BrandedElementId = string & ["Id"];
type BrandedElementAll = string & readonly string[];
enum BrandedElementE { A = "ae", B = "be" }
function brandedElementId(x: BrandedElementId): string { return String(x[0]) + x["0"]; }
function brandedElementAll(x: BrandedElementAll | string[], i: number): string { return String(x[i]) + (x[9] ?? "none"); }
function brandedElementAlone(x: BrandedElementAll, i: number): string { const { [i]: v } = x; return x[i]! + v + (x[0] ? "y" : "n"); }
function brandedElementEnum(x: BrandedElementE | number | "at"): string { if (Array.isArray(x)) { return String(x.length) + x[0]; } return String(x); }
function brandedElementRuns(): string { return brandedElementId(("abc" as unknown as string) as BrandedElementId) + brandedElementAll(("abc" as unknown as string) as BrandedElementAll, 1) + brandedElementAll(["q"], 0) + brandedElementAlone(("abc" as unknown as string) as BrandedElementAll, 2) + brandedElementEnum(BrandedElementE.A) + brandedElementEnum(3); }

function main(): string {
  return [
    privateOfTwoRuns(), privateMethodRuns(), privateTestRuns(),
    privateOfSubclassRuns(), privateOfParameterRuns(), brandByKeyRuns(),
    brandOfNumberRuns(), brandInAChainRuns(), brandOrFieldRuns(),
    optionalBrandRuns(), arrayTagRuns(), brandOrMethodRuns(),
    methodOrFieldRuns(), arrayTagInAChainRuns(), indexOfPartRuns(),
    indexByNumberRuns(), secondIndexRuns(), patternOfPartRuns(),
    restOfPartRuns(), valueOfPartRuns(), callOfPartRuns(), bytesPartRuns(),
    computedPatternRuns(), narrowedPartRuns(), compoundKeyRuns(),
    brandedWithATupleRuns(), narrowedElementRuns(), brandedElementRuns(),
  ].join(" / ");
}
