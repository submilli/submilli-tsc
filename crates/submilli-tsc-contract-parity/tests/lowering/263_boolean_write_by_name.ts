// throws: TypeError
// A property written by name on a value typed `boolean`: JavaScript (a
// module, in strict mode) throws a `TypeError` (INT-030, review round
// 13). Until `00c48549` (INT-041's re-pin) the back end gave a module
// that did not load (SUB-2359, row `primitive-write`).
function custom(): string { return "c"; }
function w(b: boolean): number { b.toString = custom; return 0; }
function main(): number { return w(true); }
