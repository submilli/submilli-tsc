// result: 837 / function / 892
// An element of an array's intersection with an index signature, by a key of
// no literals, in a pattern: the array's own elements answer. INT-131
// (I-185).

type PatternOfR = { [k: string]: number }; type PatternOfX = number[] & PatternOfR;
function patternOf(x: PatternOfX, k: string): string { const { [k]: v, foo = 3, "0": w } = x; return "" + v + foo + w; }
function patternOfRuns(): string { const e: PatternOfR = {}; const a: PatternOfX = Object.assign([7, 8], e); return patternOf(a, "1"); }

type BytesOfR = { [k: string]: number }; type BytesOfX = Uint8Array & BytesOfR;
function bytesOf(x: BytesOfX, k: string): string { return "" + x[k]; }
function bytesOfRuns(): string { return "" + typeof bytesOf; }

type DefaultOfR = { [k: string]: number }; type DefaultOfX = number[] & DefaultOfR;
function defaultOf(x: DefaultOfX, k: string): string { const { [k]: v = 9 } = x; return "" + v; }
function defaultOfRuns(): string { const e: DefaultOfR = {}; const a: DefaultOfX = Object.assign([7, 8], e); return defaultOf(a, "1") + defaultOf(a, "z") + defaultOf(a, "length"); }

function main(): string {
  return [
    patternOfRuns(), bytesOfRuns(), defaultOfRuns(),
  ].join(" / ");
}
