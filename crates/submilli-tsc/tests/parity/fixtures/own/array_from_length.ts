// DIA-004 own fixture (P-0538, P-0539): `Array.from` of a length alone.
const filled = Array.from<number>({ length: 3 });
const mapped = Array.from({ length: 3 }, (value: number) => value);
