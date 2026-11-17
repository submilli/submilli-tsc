// result: 0
// console: r
// console: k
// The receiver runs before the key, which is held by its name (INT-031).
function r(): number[] { console.log("r"); return [1, 2]; }
function k(): `${number}` { console.log("k"); return "1"; }
function main(): number { return r()[k()] === 2 ? 0 : 1; }
