// DIA-007 own fixture (P-0501): an optional chain's element access into a
// value of no array type.
declare const n: number | undefined;
const digit = n?.[0];
