// DIA-007 own fixture (P-0473, P-0623): an object of no index signature
// indexed by a `string`.
const limits = { low: 1, high: 9 };
declare const name: string;
const limit = limits[name];
