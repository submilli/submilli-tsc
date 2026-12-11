// The runtime's `BigInt` has no method (P-0425).
const big = BigInt.asIntN(64, 1n);
const odd = BigInt.parse("1");
