// throws: ReferenceError
// console: receiver
// A key that is a name runs after its receiver: the receiver's call
// logs, then the constant read before its initialization throws
// JavaScript's `ReferenceError`, before the member is read (INT-031).
function r(): RegExp { console.log("receiver"); return new RegExp("a"); }
function f(): number { return r()[K]; }
const x = f();
const K = "lastIndex";
function main(): number { return x; }
