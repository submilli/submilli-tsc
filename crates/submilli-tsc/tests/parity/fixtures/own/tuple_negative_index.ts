// DIA-007 own fixture (P-0470, P-0476, P-0500): a tuple indexed by a
// negative value, directly, through a union of tuples and in an optional
// chain.
const pair: [number, string] = [1, "a"];
const last = pair[-1];
declare const either: [number] | [number, string];
const end = either[-1];
declare const maybe: [number, string] | undefined;
const back = maybe?.[-2];
