// throws: TypeError: rk
// A failing run in an argument of a call by a key of several names
// (INT-082, I-401, D-483): the receiver and the key evaluated, then the
// argument, which throws before any method runs.
let log = "";
function logged(): string { return log; }
function L<T>(tag: string, v: T): T { log += tag; return v; }
function boom(): number { throw new TypeError(logged()); }
function f(s: string, k: "padStart" | "padEnd"): string { return L("r", s)[L("k", k)](boom(), "*"); }
function main(): string { return f("x", "padEnd"); }
