// throws: ReferenceError
// console: receiver
// The write's receiver runs, then its key, which throws before the value
// is written (INT-031).
function r(): number[] { console.log("receiver"); return [1]; }
function f(): void { r()[L] = 0; }
f();
const L = "length";
function main(): number { return 0; }
