// result: 5 / 4a / 5by / 544s / bc / 5bundefined / bq / ba11 / ba44 / a4 / 2a-b21-q / ay / bq / b121 / bq / 1,2string2z
// An element of a union that holds a type parameter's value, alone or in an
// intersection, beside an array, a tuple or a string. INT-131 (I-187,
// I-583).

function elementOf<T extends number[]>(x: number[] | (T & { e?: number }), i: number): number { return x[i]!; }
function elementOfRuns(): string { return "" + elementOf<number[]>([4, 5], 1); }

function literalOf<T extends number[]>(x: string[] | (T & { e?: number })): string { return "" + x[0]; }
function literalOfRuns(): string { return "" + literalOf<number[]>([4, 5]) + literalOf<number[]>(["a"]); }

function besideText<T extends number[]>(x: string | string[] | (T & { e?: number }), i: number): string { return "" + x[i]; }
function besideTextRuns(): string { return "" + besideText<number[]>([4, 5], 1) + besideText<number[]>("ab", 1) + besideText<number[]>(["z", "y"], 1); }

function besideATuple<T extends number[]>(x: [string, number] | (T & { e?: number })): string { return "" + x[1] + x[0]; }
function besideATupleRuns(): string { return "" + besideATuple<number[]>([4, 5]) + besideATuple<number[]>(["s", 4]); }

function brandOf<T extends string>(x: string[] | string | (T & { e?: number }), i: number): string { return "" + x[i]; }
function brandOfRuns(): string { return "" + brandOf<string>("ab", 1) + brandOf<string>(["a", "c"], 1); }

function chainOf<T extends number[]>(x: string[] | (T & { e?: number }) | undefined): string { return "" + x?.[1]; }
function chainOfRuns(): string { return "" + chainOf<number[]>([4, 5]) + chainOf<number[]>(["a", "b"]) + chainOf<number[]>(undefined); }

function tupleOf<U extends string[]>(t: U | [number, string]): string { return "" + t[1]; }
function tupleOfRuns(): string { return tupleOf<string[]>(["a", "b"]) + tupleOf<string[]>([1, "q"]); }

function arrayOf<U extends string[]>(t: U | number[], i: number): string { return "" + t[i] + t[0]; }
function arrayOfRuns(): string { return arrayOf<string[]>(["a", "b"], 1) + arrayOf<string[]>([1, 3], 0); }

function twoOf<U extends string[], V extends number[]>(t: U | V, i: number): string { return "" + t[i] + t[0]; }
function twoOfRuns(): string { return twoOf<string[], number[]>(["a", "b"], 1) + twoOf<string[], number[]>([4, 5], 0); }

function boundOf<U extends [string, number]>(t: U | number[]): string { return "" + t[0]; }
function boundOfRuns(): string { return boundOf<[string, number]>(["a", 1]) + boundOf<[string, number]>([4, 5]); }

function lengthOf<U extends string[]>(t: U | [number, string]): string { return "" + t.length + t.join("-"); }
function lengthOfRuns(): string { return lengthOf<string[]>(["a", "b"]) + lengthOf<string[]>([1, "q"]); }

function matchOf<U extends RegExpMatchArray>(t: U | string[]): string { return "" + t[0]; }
function matchOfRuns(): string { return matchOf<RegExpMatchArray>(["a", "b"]) + matchOf<RegExpMatchArray>("xy".match(/y/)!); }

function readonlyOf<U extends readonly string[]>(t: U | readonly [number, string]): string { return "" + t[1]; }
function readonlyOfRuns(): string { return readonlyOf<readonly string[]>(["a", "b"]) + readonlyOf<string[]>([1, "q"]); }

function popOf<U extends string[]>(t: (U & { e?: number }) | number[]): string { return "" + t.pop() + t.length; }
function popOfRuns(): string { return popOf<string[]>(["a", "b"]) + popOf<string[]>([1, 2]); }

function ofTextOrAnIndex<T extends string>(x: (T & { e?: 1 }) | { [k: number]: string }, i: number): unknown { return x[i]; }
function ofTextOrAnIndexRuns(): string { return String(ofTextOrAnIndex("abc", 1)) + ofTextOrAnIndex({ 1: "q" }, 1); }

function byAGenericKey<K extends "at">(x: string[] | { at: object }, k: K): unknown { return x[k]?.toString(); }
function byAGenericKeyG<K extends "at">(x: string[] | { at: `a${string}` }, k: K): string { return typeof ("" + x[k]) + `${x[k]}`.length; }
function byAGenericKeyH<K extends "at">(x: { [k: string]: string } | (string[] & { e?: number }), k: K): unknown { return (({ [k]: m }) => m)(x)?.toString(); }
function byAGenericKeyRuns(): string { return String(byAGenericKey({ at: [1, 2] }, "at")) + byAGenericKeyG({ at: "ab" }, "at") + String(byAGenericKeyH({ at: "z" }, "at")); }

function main(): string {
  return [
    elementOfRuns(), literalOfRuns(), besideTextRuns(), besideATupleRuns(),
    brandOfRuns(), chainOfRuns(), tupleOfRuns(), arrayOfRuns(), twoOfRuns(),
    boundOfRuns(), lengthOfRuns(), matchOfRuns(), readonlyOfRuns(), popOfRuns(),
    ofTextOrAnIndexRuns(), byAGenericKeyRuns(),
  ].join(" / ");
}
