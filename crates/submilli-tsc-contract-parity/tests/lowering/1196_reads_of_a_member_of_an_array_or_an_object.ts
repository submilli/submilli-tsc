// result: functionundefinedfunction / truetrue1truefalsefalse2falsetruetrue1true / functionfunction / true8 / functionfunction / functionnumbernumber / function1function9 / functionfunction / functiontrue / functiontrue / function1undefined0function9 / 19 / 19a / nfunction / sq / bq3q / 2a9 / 129 / 70
// A member read as a value, tested or bound by a pattern, that a union
// reaches as a method of an array and as a field of an object. INT-131
// (D-353).

function typeOfPush(x: number[] | { push?: (n: number) => number }): string { return typeof x.push; }
function typeOfPushRuns(): string { return typeOfPush([1]) + typeOfPush({}) + typeOfPush({ push: (n: number) => n }); }

function comparedPush(x: number[] | { push?: (n: number) => number }): string { return String(x.push !== undefined) + !!x.push + (x.push ? 1 : 2) + ("push" in x); }
function comparedPushRuns(): string { return String(comparedPush([1])) + comparedPush({}) + comparedPush({ push: (n: number) => n }); }

function pushValue(x: number[] | { push: (n: number) => number }): string { const g = x.push; return typeof g; }
function pushValueRuns(): string { return pushValue([1]) + pushValue({ push: (n: number) => n }); }

function calledValue(x: number[] | { push: (n: number) => number }): string { const g = x.push; try { return String(g(1)); } catch (e) { return String(e instanceof TypeError); } }
function calledValueRuns(): string { return calledValue([1]) + calledValue({ push: (n: number) => n + 7 }); }

function reboundValue(x: number[] | { push: (n: number) => number }, y: number[]): string { const o = { push: x.push, length: 0 }; return typeof o.push; }
function reboundValueRuns(): string { return reboundValue([1], []) + reboundValue({ push: (n: number) => n + 7 }, []); }

function keysRead(x: string[] | { push: (s: string) => number; length: number }, k: "push" | "length"): string { return typeof x[k]; }
function keysReadRuns(): string { return keysRead(["z"], "push") + keysRead({ push: (s: string) => s.length + 40, length: 3 }, "length") + keysRead(["z"], "length"); }

function patternPush(x: number[] | { push: (n: number) => number; length: number }): string { const { push, length } = x; return typeof push + length; }
function patternPushRuns(): string { return patternPush([1]) + patternPush({ push: (n: number) => n, length: 9 }); }

function typeOfToString(x: number[] | { toString: () => string }): string { return typeof x.toString; }
function typeOfToStringRuns(): string { return typeOfToString([1, 2]) + typeOfToString({ toString: () => "me" }); }

function typeOfPart(x: number[] & { e?: number }): string { return typeof x.indexOf + !!x.pop; }
function typeOfPartRuns(): string { return typeOfPart([1]); }

function typeOfPartOrArray(x: (number[] & { e?: number }) | string[]): string { return typeof x.indexOf + !!x.pop; }
function typeOfPartOrArrayRuns(): string { return typeOfPartOrArray([1]); }

function typeOfPartOrObject(x: (number[] & { e?: number }) | { pop?: () => number }): string { return typeof x.pop + (x.pop ? x.pop() : 0); }
function typeOfPartOrObjectRuns(): string { return typeOfPartOrObject([1]) + typeOfPartOrObject({}) + typeOfPartOrObject({ pop: () => 9 }); }

function callOfPart(x: (number[] & { e?: number }) | { pop: () => number }): string { return "" + x.pop(); }
function callOfPartRuns(): string { return callOfPart([1]) + callOfPart({ pop: () => 9 }); }

function callOfTextPart(x: (number[] & { e?: number }) | string[] | { pop: () => number }): string { return "" + x.pop(); }
function callOfTextPartRuns(): string { return callOfTextPart([1]) + callOfTextPart({ pop: () => 9 }) + callOfTextPart(["a"]); }

function elementsValue(x: string | readonly string[]): string { if (Array.isArray(x)) { return typeof x.concat; } return "n"; }
function elementsValueRuns(): string { return elementsValue("a") + elementsValue(["b", "c"]); }

function patternDefault(x: number | readonly string[]): string { if (Array.isArray(x)) { const { 7: w = "q" } = x; return "" + w; } return "s"; }
function patternDefaultRuns(): string { return patternDefault(3) + patternDefault(["b", "c"]); }

function nestedDefault(x: string | { [n: number]: unknown }, i: number): string { const { [i]: w = "q" } = x; return "" + w; }
function nestedDefaultRuns(): string { return nestedDefault("abc", 1) + nestedDefault("abc", 9) + nestedDefault({ 7: 3 }, 7) + nestedDefault({ 7: 3 }, 1); }

interface ArrayAsObjectP { pop(): number | undefined }
function arrayAsObject(x: string[] | ArrayAsObjectP): string { return "" + x.pop(); }
function arrayAsObjectRuns(): string { const n: ArrayAsObjectP = [1, 2]; return arrayAsObject(n) + arrayAsObject(["a"]) + arrayAsObject({ pop: () => 9 }); }

interface BytesAsObjectP { indexOf(n: number): number }
function bytesAsObject(x: number[] | BytesAsObjectP): string { return "" + x.indexOf(2); }
function bytesAsObjectRuns(): string { const n: BytesAsObjectP = new Uint8Array([1, 2]); return bytesAsObject(n) + bytesAsObject([1, 1, 2]) + bytesAsObject({ indexOf: (n: number) => 9 }); }

function matchOrObject(x: RegExpMatchArray | { indexOf: (s: string) => number }): string { return "" + x.indexOf("a"); }
function matchOrObjectRuns(): string { return matchOrObject({ indexOf: (s: string) => 7 }) + matchOrObject("xay".match(/a/)!); }

function main(): string {
  return [
    typeOfPushRuns(), comparedPushRuns(), pushValueRuns(), calledValueRuns(),
    reboundValueRuns(), keysReadRuns(), patternPushRuns(), typeOfToStringRuns(),
    typeOfPartRuns(), typeOfPartOrArrayRuns(), typeOfPartOrObjectRuns(),
    callOfPartRuns(), callOfTextPartRuns(), elementsValueRuns(),
    patternDefaultRuns(), nestedDefaultRuns(), arrayAsObjectRuns(),
    bytesAsObjectRuns(), matchOrObjectRuns(),
  ].join(" / ");
}
