// DIA-007 own fixture (P-0498): an optional chain's array index of no
// `number` type.
declare const xs: number[] | undefined;
declare const key: string;
const value = xs?.[key];
