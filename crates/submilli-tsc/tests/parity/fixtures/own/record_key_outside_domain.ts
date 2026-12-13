// DIA-007 own fixture (P-0622): a key outside the keys an index
// signature takes.
declare const attributes: { [key: `data-${string}`]: string };
declare const name: string;
const value = attributes[name];
