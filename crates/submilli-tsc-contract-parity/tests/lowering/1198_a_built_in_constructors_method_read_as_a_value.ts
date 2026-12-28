// result: true / functiontruefalsetrue / functiontruefalse / functiontrue / functionfalsefunctiontrue / AB / true / true,false / functiontruefalsefunctiontruetrue / functiontruefunctionfalse / truetruetruefalsefalsefalse / truetruetruetrue / truetruefalsefalse / 23 / truetrue
// A function of `Number`, `String` or `Array` read off a value of the
// constructor's type: by name, by key, by a pattern and beside another
// object. INT-131 (I-267).

function byName(x: NumberConstructor): string { const g = x.isInteger; return String(g(3)); }
function byNameRuns(): string { return byName(Number); }

function constructorOf(x: NumberConstructor): string { const g = x.isInteger; return typeof g + g(1) + g(1.5) + (x === Number); }
function constructorOfRuns(): string { return constructorOf(Number); }

function byKey(x: NumberConstructor): string { const k = "isInteger"; const g = x[k]; return typeof g + g(1) + g(1.5); }
function byKeyRuns(): string { return byKey(Number); }

function byPattern(x: NumberConstructor): string { const { isInteger } = x; return typeof isInteger + isInteger(1); }
function byPatternRuns(): string { return byPattern(Number); }

function byKeys(x: NumberConstructor, k: "isInteger" | "isFinite"): string { const g = x[k]; return typeof g + g(1.5); }
function byKeysRuns(): string { return byKeys(Number, "isInteger") + byKeys(Number, "isFinite"); }

function fromCodes(x: StringConstructor): string { const g = x.fromCharCode; return "" + g(65, 66); }
function fromCodesRuns(): string { return fromCodes(String); }

function isArrayOf(x: ArrayConstructor): string { const g = x.isArray; return "" + g([1]); }
function isArrayOfRuns(): string { return isArrayOf(Array); }

function passedOn(x: NumberConstructor): string { return [1, 1.5].map(x.isInteger).join(); }
function passedOnRuns(): string { return passedOn(Number); }

function besideAnObject(x: NumberConstructor | { isInteger: (n: unknown) => boolean }): string { const g = x.isInteger; return typeof g + g(1) + x.isInteger(1.5); }
function besideAnObjectRuns(): string { return besideAnObject(Number) + besideAnObject({ isInteger: (n: unknown) => true }); }

interface HeldAtATypeN { isInteger(n: unknown): boolean }
function heldAtAType(x: NumberConstructor | HeldAtATypeN): string { const { isInteger } = x; return typeof isInteger + isInteger(1); }
function heldAtATypeRuns(): string { return heldAtAType(Number) + heldAtAType({ isInteger: (n: unknown) => false }); }

function unionByKey(x: NumberConstructor | { isInteger: (n: unknown) => boolean }, k: "isInteger"): string { const f = x[k]; return String(f(2)) + x[k](3) + x.isInteger(4); }
function unionByKeyRuns(): string { return unionByKey(Number, "isInteger") + unionByKey({ isInteger: () => false }, "isInteger"); }

function unionByKeys(x: NumberConstructor | { isInteger: (n: unknown) => boolean; isFinite: (n: unknown) => boolean }, k: "isInteger" | "isFinite"): string { const f = x[k]; return String(f(2)) + x[k](3); }
function unionByKeysRuns(): string { return unionByKeys(Number, "isInteger") + unionByKeys({ isInteger: () => false, isFinite: () => true }, "isFinite"); }

function finiteOf(x: NumberConstructor | { isFinite: (n: unknown) => boolean }): string { const f = x.isFinite; return String(f(2)) + x.isFinite(3); }
function finiteOfRuns(): string { return finiteOf(Number) + finiteOf({ isFinite: () => false }); }

function parsed(x: NumberConstructor): string { const f = x.parseFloat; return String(f("2")) + x.parseFloat("3"); }
function parsedRuns(): string { return parsed(Number); }

function oneOfTwo(x: NumberConstructor, k: "isInteger" | "isFinite"): string { const f = x[k]; return String(f(2)) + x[k](3); }
function oneOfTwoRuns(): string { return oneOfTwo(Number, "isInteger"); }

function main(): string {
  return [
    byNameRuns(), constructorOfRuns(), byKeyRuns(), byPatternRuns(),
    byKeysRuns(), fromCodesRuns(), isArrayOfRuns(), passedOnRuns(),
    besideAnObjectRuns(), heldAtATypeRuns(), unionByKeyRuns(),
    unionByKeysRuns(), finiteOfRuns(), parsedRuns(), oneOfTwoRuns(),
  ].join(" / ");
}
