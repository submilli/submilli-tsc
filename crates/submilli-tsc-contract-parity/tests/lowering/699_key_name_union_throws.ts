// throws: TypeError: true
// A failing run after a member named by a key of several names (INT-080,
// I-270).
function g(k: "isInteger" | "isFinite"): boolean { return Number[k](2.5); }
function main(): number { throw new TypeError(String(g("isFinite"))); }
