// result: 241 / 1430 / 1412 / 241undefined / 241true / zq0undefineda / 211none / 128 / 1:02:1truefalse1+21true12:03:1truefalse2+30true2 / 1,221,32 / 321520 / 2713 / 241 / 241 / 241 / 23 / 7xgyhw / a,bjundefined / 40|1 / BuW / 32 / 31 / 3,1,7|7-2-9,2+9,1 / 3,1|7,2,9,2,9|x,y,y|4,4|4,5,5 / falsetruetrue / z1b / o[object Object]1,2Error: e0,0 / 17trueundefined / 37truetrue5undefined / 1;13;3s;sq;q / 111666333666666 / 112undefined12672532 / 12.0undefinedundefinedundefinedundefined77.0 / 1 / 17 / 2z,a41
// A call of a member that a union reaches as a method of an array, a byte
// array, a string or a class and as a field of an object: the value decides,
// and each call keeps its own defaults, callbacks and rest parameters.
// INT-131 (D-248).

interface PushOfP { push(s: string): number }
function pushOf(x: string[] | PushOfP): number { return x.push("a"); }
function pushOfRuns(): string { return String(pushOf(["z"])) + pushOf({ push: (s: string) => s.length + 40 }); }

function atOfThree(x: number[] | Uint8Array | { indexOf: (s: number) => number }): string { return String(x.indexOf(3)); }
function atOfThreeRuns(): string { return atOfThree([1, 3]) + atOfThree({ indexOf: (s: number) => s + 40 }) + atOfThree(new Uint8Array([3])); }

function indexOfThree(x: string | string[] | { indexOf: (s: string) => number }): string { return String(x.indexOf("a")); }
function indexOfThreeRuns(): string { return indexOfThree(["b", "a"]) + indexOfThree({ indexOf: (s: string) => s.length + 40 }) + indexOfThree("bca"); }

function optionalPush(x: string[] | { push?: (s: string) => number }): string { return String(x.push?.("a")); }
function optionalPushRuns(): string { return optionalPush(["z"]) + optionalPush({ push: (s: string) => s.length + 40 }) + optionalPush({}); }

function assertedPush(x: string[] | { push?: (s: string) => number }): string { return String(x.push!("a")); }
function assertedPushRuns(): string { let r = assertedPush(["z"]) + assertedPush({ push: (s: string) => s.length + 40 }); try { r += assertedPush({}); } catch (e) { r += e instanceof TypeError; } return r; }

function optionalAt(x: string | string[] | { at?: (s: number) => string | undefined }): string { return String(x.at?.(0)); }
function optionalAtRuns(): string { return optionalAt(["z"]) + optionalAt({ at: (s: number) => "q" + s }) + optionalAt({}) + optionalAt("abc"); }

function narrowedCall(x: number[] | { push?: (n: number) => number }): string { if (x.push) { return String(x.push(4)); } return "none"; }
function narrowedCallRuns(): string { return narrowedCall([1]) + narrowedCall({ push: (n: number) => n + 7 }) + narrowedCall({}); }

interface CallbacksP { forEach(cb: (v: number) => void): void }
function callbacks(x: number[] | CallbacksP): string { let s = ""; x.forEach((v: number) => { s += v; }); return s; }
function callbacksRuns(): string { return callbacks([1, 2]) + callbacks({ forEach: (cb: (v: number) => void) => { cb(8); } }); }

function byteCallbacks(x: number[] | Uint8Array): string { let s = ""; x.forEach((v, i) => { s += v + ":" + i; }); return s + x.some((v) => v === 2) + x.every((v) => v === 2) + x.join("+") + x.indexOf(2) + x.includes(2) + x.at(0); }
function byteCallbacksRuns(): string { return byteCallbacks([1, 2]) + byteCallbacks(new Uint8Array([2, 3])); }

function byteSlice(x: number[] | Uint8Array): string { const y = x.slice(1); return y.length + "," + y[0] + x.fill(3).length; }
function byteSliceRuns(): string { return byteSlice([1, 2]) + byteSlice(new Uint8Array([2, 3])); }

function byteReduce(x: number[] | Uint8Array): string { return String(x.reduce((a, b) => a + b, 0)) + x.find((v) => v > 1) + x.findIndex((v) => v > 1); }
function byteReduceRuns(): string { return byteReduce([1, 2]) + byteReduce(new Uint8Array([2, 3])); }

class OfAClassC { push(s: string): number { return s.length + 70; } }
function ofAClass(x: string[] | OfAClassC | { push: (s: string) => number }): string { return String(x.push("a")); }
function ofAClassRuns(): string { return ofAClass(["a"]) + ofAClass(new OfAClassC()) + ofAClass({ push: (s: string) => 3 }); }

function typeParameter<T extends string[]>(x: T | { push: (s: string) => number }): number { return x.push("a"); }
function typeParameterRuns(): string { return String(typeParameter<string[]>(["z"])) + typeParameter<string[]>({ push: (s: string) => s.length + 40 }); }

function literalKey(x: string[] | { push: (s: string) => number }): number { return x["push"]("a"); }
function literalKeyRuns(): string { return String(literalKey(["z"])) + literalKey({ push: (s: string) => s.length + 40 }); }

function constantKey(x: string[] | { push: (s: string) => number }): number { const k = "push"; return x[k]("a"); }
function constantKeyRuns(): string { return String(constantKey(["z"])) + constantKey({ push: (s: string) => s.length + 40 }); }

function severalKeys(x: string[] | { push: (s: string) => number; unshift: (s: string) => number }, k: "push" | "unshift"): number { return x[k]("a"); }
function severalKeysRuns(): string { return String(severalKeys(["z"], "push")) + severalKeys({ push: (s: string) => s.length + 40, unshift: (s: string) => 3 }, "unshift"); }

function argumentOrder(x: () => string[] | { push: (s: string) => number }, g: () => string): number { return x().push(g()); }
function argumentOrderRuns(): string { let o = ""; const r = argumentOrder(() => { o += "x"; return ["a"]; }, () => { o += "g"; return "z"; }) + argumentOrder(() => { o += "y"; return { push: (s: string) => { o += s; return 5; } }; }, () => { o += "h"; return "w"; }); return r + o; }

function defaults(x: string[] | { join: (s?: string) => string }): string { return x.join(); }
function defaultsRuns(): string { return defaults(["a", "b"]) + defaults({ join: (s?: string) => "j" + s }); }

function overloads(x: number[] | { splice: (a: number, b: number) => number[] }): string { return x.splice(0, 1).join("|"); }
function overloadsRuns(): string { return overloads([4, 5]) + overloads({ splice: (a: number, b: number) => [a, b] }); }

function resultUsed(x: string[] | { pop: () => string | undefined }): string { const r = x.pop(); return r === undefined ? "u" : r.toUpperCase(); }
function resultUsedRuns(): string { return resultUsed(["a", "b"]) + resultUsed([]) + resultUsed({ pop: () => "w" }); }

function restArguments(x: string[] | { push: (...s: string[]) => number }): string { return String(x.push("a", "b")); }
function restArgumentsRuns(): string { return restArguments(["q"]) + restArguments({ push: (...s: string[]) => s.length }); }

function spreadArguments(x: string[] | { push: (...s: string[]) => number }, w: string[]): string { return String(x.push(...w)); }
function spreadArgumentsRuns(): string { return spreadArguments(["q"], ["a", "b"]) + spreadArguments({ push: (...s: string[]) => s.length }, ["z"]); }

class OptionalSliceA { v = 3; slice?(i?: number): number[] { return [i ?? this.v]; } indexOf(n: number, from?: number): number { return n + (from ?? 5); } }
function optionalSlice(u: OptionalSliceA | number[]): string { return u.slice?.()?.join("-") + "," + u.slice!(1).join("+") + "," + u.indexOf!(2); }
function optionalSliceRuns(): string { return optionalSlice(new OptionalSliceA()) + "|" + optionalSlice([7, 2, 9]); }

class SliceOfFourA { v = 3; slice?(i?: number): number[] { return [i ?? this.v]; } }
function sliceOfFour(u: SliceOfFourA | number[] | Uint8Array | { slice: (i?: number) => unknown }): string { return String(u.slice?.()) + "," + String(u.slice!(1)); }
function sliceOfFourRuns(): string { const h: { slice: (i?: number) => unknown } = ["x", "y"]; return sliceOfFour(new SliceOfFourA()) + "|" + sliceOfFour([7, 2, 9]) + "|" + sliceOfFour(h) + "|" + sliceOfFour({ slice: () => 4 }) + "|" + sliceOfFour(new Uint8Array([4, 5])); }

class IncludesOfC { a = "z"; includes(k: string): boolean { return k === this.a; } }
function includesOf(u: string[] | { includes: (k: string) => boolean }): boolean { return u.includes("a"); }
function includesOfRuns(): string { return "" + includesOf(new IncludesOfC()) + includesOf(["a"]) + includesOf({ includes: () => true }); }

interface SliceOfS { slice(n: number): string[] }
class SliceOfC implements SliceOfS { a = "z"; slice(n: number): string[] { return [this.a + n]; } }
function sliceOf(u: string[] | SliceOfS): string { return u.slice(1).join(); }
function sliceOfRuns(): string { return sliceOf(new SliceOfC()) + sliceOf(["a", "b"]); }

interface TextOfT { toString(): string }
type TextOfB = { toString: () => string };
function textOf(u: TextOfT | TextOfB | number[] | Uint8Array): string { return u.toString(); }
function textOfRuns(): string { return textOf({ toString: () => "o" }) + textOf({}) + textOf([1, 2]) + textOf(new Error("e")) + textOf(new Uint8Array(2)); }

function optionalKeys(u: { at?: (i: number) => number; includes?: (i: number) => boolean } | number[], k: "at" | "includes"): unknown { return u[k]?.(0); }
function optionalKeysRuns(): string { return String(optionalKeys({ at: () => 1, includes: () => true }, "at")) + optionalKeys([7], "at") + optionalKeys([0], "includes") + optionalKeys({}, "at"); }

class OptionalKeysOfFourA { v = 3; at?(i: number): number { return i + this.v; } includes?(i: number): boolean { return i === this.v; } }
function optionalKeysOfFour(u: OptionalKeysOfFourA | number[] | Uint8Array | { at: (i: number) => number; includes?: (i: number) => boolean }, k: "at" | "includes"): unknown { return u[k]?.(0); }
function optionalKeysOfFourRuns(): string { return String(optionalKeysOfFour(new OptionalKeysOfFourA(), "at")) + optionalKeysOfFour([7], "at") + optionalKeysOfFour([0], "includes") + optionalKeysOfFour(new Uint8Array(2), "includes") + optionalKeysOfFour({ at: () => 5 }, "at") + optionalKeysOfFour({ at: () => 5 }, "includes"); }

class ByKeyOfFourK { v = 3; at(i: number): number { return this.v; } }
function byKeyOfFour(x: number[] | ByKeyOfFourK | string | { at?: (n: number) => string }, k: "at"): string { return "" + x[k]?.(0) + ";" + x[k]!(0); }
function byKeyOfFourRuns(): string { return byKeyOfFour([1, 2], "at") + byKeyOfFour(new ByKeyOfFourK(), "at") + byKeyOfFour("s", "at") + byKeyOfFour({ at: () => "q" }, "at"); }

class KeyOrderK { v = 3; at(i: number): number { return this.v; } }
let keyOrderN = 0; function keyOrderKk(): "at" { keyOrderN++; return "at"; }
function keyOrderR(x: number[] | KeyOrderK): number[] | KeyOrderK { keyOrderN = keyOrderN * 10 + 5; return x; }
function keyOrder(x: number[] | KeyOrderK): string { return "" + keyOrderR(x)[keyOrderKk()](0) + keyOrderR(x)[keyOrderKk()]?.(0) + keyOrderR(x)[keyOrderKk()]!(0) + keyOrderN; }
function keyOrderRuns(): string { return keyOrder([1, 2]) + keyOrder(new KeyOrderK()); }

let optionalKeyOrderN = 0; function optionalKeyOrderKk(): "at" { optionalKeyOrderN++; return "at"; }
function optionalKeyOrderR(x: number[] | { at?: (n: number) => number }): number[] | { at?: (n: number) => number } { optionalKeyOrderN = optionalKeyOrderN * 10 + 5; return x; }
function optionalKeyOrder(x: number[] | { at?: (n: number) => number }): string { return "" + optionalKeyOrderR(x)[optionalKeyOrderKk()]?.((optionalKeyOrderN = optionalKeyOrderN * 2, 0)) + optionalKeyOrderN; }
function optionalKeyOrderRuns(): string { return optionalKeyOrder([1, 2]) + optionalKeyOrder({}) + optionalKeyOrder({ at: () => 7 }); }

function keyInAChain(x: number[] | { at?: (n: number) => number } | undefined, k: "at"): string { return "" + x?.[k]?.(0) + x?.[k]?.(1)?.toFixed(1); }
function keyInAChainRuns(): string { return keyInAChain([1, 2], "at") + keyInAChain({}, "at") + keyInAChain(undefined, "at") + keyInAChain({ at: () => 7 }, "at"); }

function keyedDefaults(x: { lastIndexOf?: (n: number) => number } | number[], k: "lastIndexOf"): string { return "" + x[k]?.(2); }
function keyedDefaultsRuns(): string { return keyedDefaults([1, 2, 1], "lastIndexOf"); }

function arrayPart(x: (number[] & { e?: number }) | string[]): string { return String(x.pop()); }
function arrayPartRuns(): string { return arrayPart([1]) + arrayPart(["7"]); }

function pushTwo(x: string[] | { push: (s: string) => number }): number { return x.push("a"); }
function pushTwoRuns(): string { const a = ["z"]; return String(pushTwo(a)) + a.join() + pushTwo({ push: (s: string) => s.length + 40 }); }

function main(): string {
  return [
    pushOfRuns(), atOfThreeRuns(), indexOfThreeRuns(), optionalPushRuns(),
    assertedPushRuns(), optionalAtRuns(), narrowedCallRuns(), callbacksRuns(),
    byteCallbacksRuns(), byteSliceRuns(), byteReduceRuns(), ofAClassRuns(),
    typeParameterRuns(), literalKeyRuns(), constantKeyRuns(), severalKeysRuns(),
    argumentOrderRuns(), defaultsRuns(), overloadsRuns(), resultUsedRuns(),
    restArgumentsRuns(), spreadArgumentsRuns(), optionalSliceRuns(),
    sliceOfFourRuns(), includesOfRuns(), sliceOfRuns(), textOfRuns(),
    optionalKeysRuns(), optionalKeysOfFourRuns(), byKeyOfFourRuns(),
    keyOrderRuns(), optionalKeyOrderRuns(), keyInAChainRuns(),
    keyedDefaultsRuns(), arrayPartRuns(), pushTwoRuns(),
  ].join(" / ");
}
