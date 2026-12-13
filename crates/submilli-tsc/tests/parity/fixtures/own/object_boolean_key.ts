// DIA-007 own fixture (P-0620): an object indexed by a key of no string or
// number type.
const counts: Record<string, number> = {};
declare const flag: boolean;
const count = counts[flag];
