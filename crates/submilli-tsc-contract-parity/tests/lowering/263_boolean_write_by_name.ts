// throws: TypeError
// A property written by name on a value typed `boolean`: JavaScript (a
// module, in strict mode) throws a `TypeError` (INT-030, review round
// 13). The back end at the pin gives a module that does not load
// (SUB-2359, row `primitive-write`).
function custom(): string { return "c"; }
function w(b: boolean): number { b.toString = custom; return 0; }
function main(): number { return w(true); }
