// result: functionfunction / trueq / function1function1undefined2 / functionfunction / functiontrue3 / function5.0 / true / functiontrue / functionfunction / trueutrue / functionfunction / false5false5trueundefined / trueu / functionfunctionfunctionfunction / functionfunction / functionfunction
// The method of a string, a number or a boolean kept as a value where the
// value may be an object with a member of the name. INT-131 (I-267).

interface CharAtOfHasCharAt { charAt(n: number): string }
function charAtOf(x: string | CharAtOfHasCharAt): string { const g = x.charAt; return typeof g; }
function charAtOfRuns(): string { return charAtOf("abc") + charAtOf({ charAt: (n) => "z" + n }); }

function charAtCalled(x: string | { charAt: (i: number) => string }): string { const g = x.charAt; try { return g(1); } catch (e) { return "" + (e instanceof TypeError); } }
function charAtCalledRuns(): string { return charAtCalled("abc") + charAtCalled({ charAt: (i: number) => "q" }); }

function optionalAt(x: string | { at?: (n: number) => string }): string { const g = x.at; return typeof g + (g ? 1 : 2); }
function optionalAtRuns(): string { return optionalAt({ at: (n: number) => "o" }) + optionalAt("a") + optionalAt({}); }

function toFixedOf(x: number | { toFixed: (n: number) => string }): string { const g = x.toFixed; return typeof g; }
function toFixedOfRuns(): string { return toFixedOf({ toFixed: (n: number) => "o" }) + toFixedOf(4); }

interface OwnTextH { charAt(i: number): string }
function ownTextG(h: { charAt?: (i: number) => string }): string { const c = h.charAt; const o = { charAt: c }; return typeof c + (c === h.charAt) + ("abc".length); }
function ownTextRuns(): string { const h: OwnTextH = "abc"; return ownTextG(h as { charAt?: (i: number) => string }); }

interface OwnNumberH { toFixed(i: number): string }
function ownNumberG(h: OwnNumberH): string { const c = h.toFixed; return typeof c + h.toFixed(1); }
function ownNumberRuns(): string { return ownNumberG(5); }

interface ReboundH { toFixed(i: number): string }
function reboundG(h: ReboundH): string { const c = h.toFixed; try { return c(1); } catch (e) { return "" + (e instanceof TypeError); } }
function reboundRuns(): string { return reboundG(5); }

interface OwnBooleanH { valueOf(): boolean }
function ownBooleanG(h: OwnBooleanH): string { const c = h.valueOf; return typeof c + h.valueOf(); }
function ownBooleanRuns(): string { return ownBooleanG(true); }

function patternOfG(h: string | { charAt: (i: number) => string }): string { const { charAt } = h; return typeof charAt; }
function patternOfRuns(): string { return patternOfG("a") + patternOfG({ charAt: (i: number) => "u" }); }

function patternOfArrayG(h: number[] | string | { at: (i: number) => string }): string { const { at } = h; try { return "" + at(0); } catch (e) { return "" + (e instanceof TypeError); } }
function patternOfArrayRuns(): string { return patternOfArrayG("a") + patternOfArrayG({ at: (i: number) => "u" }) + patternOfArrayG([1]); }

function overloadedOfG(h: string | { split: (i: string) => string[] }): string { const o = h.split; return typeof o; }
function overloadedOfRuns(): string { return overloadedOfG("a") + overloadedOfG({ split: (i: string) => ["u"] }); }

function optionalCallG(h: string | { at?: (i: number) => string }): string { const o = h.at; return "" + (o === undefined) + (h.at && 5); }
function optionalCallRuns(): string { return optionalCallG("a") + optionalCallG({ at: (i: number) => "u" }) + optionalCallG({}); }

function passedOnK(f: (i: number) => string): string { try { return f(1); } catch (e) { return "" + (e instanceof TypeError); } }
function passedOnG(h: string | { charAt: (i: number) => string }): string { return passedOnK(h.charAt); }
function passedOnRuns(): string { return passedOnG("a") + passedOnG({ charAt: (i: number) => "u" }); }

function byKeyG(h: string | { charAt: (i: number) => string }): string { const x = h["charAt"]; const kk = "charAt"; const y = h[kk]; return typeof x + typeof y; }
function byKeyRuns(): string { return byKeyG("a") + byKeyG({ charAt: (i: number) => "u" }); }

function byKeysG(h: string | { charAt: (i: number) => string; charCodeAt: (n: number) => number }, k: "charAt" | "charCodeAt"): string { const x = h[k]; return typeof x; }
function byKeysRuns(): string { return byKeysG("a", "charAt") + byKeysG({ charAt: (i: number) => "u", charCodeAt: (n: number) => n }, "charCodeAt"); }

function ofBooleanG(h: boolean | { valueOf: () => boolean }): string { const x = h.valueOf; return typeof x; }
function ofBooleanRuns(): string { return ofBooleanG(true) + ofBooleanG({ valueOf: () => false }); }

function main(): string {
  return [
    charAtOfRuns(), charAtCalledRuns(), optionalAtRuns(), toFixedOfRuns(),
    ownTextRuns(), ownNumberRuns(), reboundRuns(), ownBooleanRuns(),
    patternOfRuns(), patternOfArrayRuns(), overloadedOfRuns(),
    optionalCallRuns(), passedOnRuns(), byKeyRuns(), byKeysRuns(),
    ofBooleanRuns(),
  ].join(" / ");
}
