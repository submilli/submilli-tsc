// result: 5; 5; 7; 5,3,5,4,2,2,6,5,5,5,5,1; 5xtrue,5xtrue,7yfalse,1xtrue,5abtrue; 5; 7,4; 7,4; own,own,default,own,own,default,own,own,own,default7,default5
// A default of a nested pattern of a parameter whose own default lacks the
// property, and the names a string, an array or a function has (I-2786,
// D-1848, INT-460).
function g_1({ s, q: { u, t: { z } = { z: 3 } } } = { s: 1, q: { u: 2 } }): number { return u + z; }
function form1(): number { return g_1(); }
function g_2({ q: { u, length = 5 } } = { q: { u: "s" } }): number { return length; }
function form2(): number { return g_2(); }
function g_3({ q: { u, call = 5 } } = { q: { u: 2 } }): number { return u + call; }
function form3(): number { return g_3(); }
function g_4({ q: { u, length = 5 } } = { q: { u: "s" } }): number { return length; }
function h_4({ q: { length = 5 } } = { q: {} }): number { return length; }
function f_4(a: number, b: number): number { return a; }
function form4(): string { const o = { q: { u: "a", length: 3 } }; return [g_4(), g_4(o), h_4(), h_4({ q: "abcd" }), h_4({ q: [1, 2] }), h_4({ q: f_4 }), h_4({ q: new Uint8Array(6) }), h_4({ q: 3 }), h_4({ q: true }), h_4({ q: 1n }), h_4({ q: new Map([[1, 2]]) }), g_4({ q: Object.assign((a: number) => a, { u: "s" }) })].join(); }
function g_5({ q: { size = 5, source = "x", stack = "s" } } = { q: {} }): string { return `${size}${source}${stack === "s"}`; }
function form5(): string { return [g_5(), g_5({ q: 1 }), g_5({ q: { size: 7, source: "y", stack: "t" } as {} }), g_5({ q: new Map([[1, 2]]) }), g_5({ q: /ab/ })].join(); }
function n_6({ q: { u, t: { z } = { z: 3 } } } = { q: { u: 2 } }): number { return u + z; }
function form6(): string { return [n_6()].join(); }
function g_7({ q: { u, t = 5 } } = { q: { u: 2 } }): number { return u + t; }
function form7(): string { const o = { q: { u: 1, t: 3 } }; return [g_7(), g_7(o)].join(); }
function g_8({ q: { u, t = 5 } } = { q: { u: 2 } }): number { return u + t; }
function form8(): string { const o = { q: { u: 1, t: 3 } }; const a = g_8(); const b = g_8(o); return [a, b].join(); }
// A name JavaScript's value has and the prelude does not declare is never the
// default in silence: the read gives the value's or throws (D-1848).
function g_9({ q: { stack = "none" } } = { q: {} }): string { return stack === "none" ? "default" : "own"; }
function h_9({ q: { hasIndices = true } } = { q: {} }): string { return hasIndices === true ? "default" : "own"; }
function k_9({ q: { take = 5 } } = { q: {} }): string { return typeof take === "number" ? `default${take}` : "own"; }
function t_9(f: () => string): string { try { return f(); } catch (e) { return e instanceof TypeError ? "own" : "?"; } }
class E_9 extends Error { stack = "mine"; }
function form9(): string { return [t_9(() => g_9({ q: new Error("x") })), t_9(() => g_9({ q: new RangeError("x") })), t_9(() => g_9({ q: {} })), t_9(() => g_9({ q: { stack: "z" } as {} })), t_9(() => h_9({ q: /a/ })), t_9(() => h_9({ q: new Map([[1, 2]]) })), t_9(() => k_9({ q: [1].values() })), t_9(() => k_9({ q: new Set([1]).values() })), t_9(() => k_9({ q: new Map([[1, 2]]).entries() })), t_9(() => k_9({ q: { take: 7 } as {} })), t_9(() => k_9())].join(); }
function main(): string {
  return [
    form1(),
    form2(),
    form3(),
    form4(),
    form5(),
    form6(),
    form7(),
    form8(),
    form9(),
  ].join("; ");
}
