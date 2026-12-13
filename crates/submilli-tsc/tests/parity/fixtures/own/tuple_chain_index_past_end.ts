// DIA-007 own fixture (P-0499): an optional chain's element access past a
// tuple's end.
declare const pair: [number, string] | undefined;
const fifth = pair?.[4];
