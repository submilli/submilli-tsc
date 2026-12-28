// result: 8 / 8true2782true278 / 8no / 6766 / n8 / true2false2
// An element of an array's intersection with an index signature by a key of
// no literals: read, written, tested and by a template or a type parameter.
// INT-131 (I-185).

type NumericKeyR = { [k: string]: number }; type NumericKeyX = number[] & NumericKeyR;
function numericKey(x: NumericKeyX, k: `${number}`): string { return "" + x[k]; }
function numericKeyRuns(): string { const r: NumericKeyR = {}; const a: NumericKeyX = Object.assign([7, 8], r); return numericKey(a, "1"); }

type TextKeyR = { [k: string]: number }; type TextKeyX = number[] & TextKeyR;
function textKey(x: TextKeyX, k: string): string { return "" + x[k] + (k in x) + x["length"] + x["0"] + x[1]; }
function textKeyRuns(): string { const r: TextKeyR = {}; const a: TextKeyX = Object.assign([7, 8], r); return textKey(a, "1") + textKey(a, "length"); }

type KeyParameterR = { [k: string]: number }; type KeyParameterX = number[] & KeyParameterR;
function keyParameter<K extends string>(x: KeyParameterX, k: K): string { return "" + (x[k] ?? "no"); }
function keyParameterRuns(): string { const e: KeyParameterR = {}; const a: KeyParameterX = Object.assign([7, 8], e); return keyParameter(a, "1") + keyParameter(a, "zz"); }

type WrittenKeyR = { [k: string]: number }; type WrittenKeyX = number[] & WrittenKeyR;
function writtenKey(x: WrittenKeyX, k: string): string { x[k] = 4; x[k]! += 2; return "" + x[k] + x[0]; }
function writtenKeyRuns(): string { const e: WrittenKeyR = {}; const a: WrittenKeyX = Object.assign([7, 8], e); return writtenKey(a, "1") + writtenKey(a, "0"); }

type NarrowedKeyR = { [k: string]: number | string }; type NarrowedKeyX = number[] & NarrowedKeyR;
function narrowedKey(x: NarrowedKeyX, k: string): string { const v = x[k]; if (typeof x[k] === "number") { return "n" + v; } return "s"; }
function narrowedKeyRuns(): string { const e: NarrowedKeyR = {}; const a: NarrowedKeyX = Object.assign([7, 8], e); return narrowedKey(a, "1"); }

type TestedKeyR = { [k: string]: number }; type TestedKeyX = number[] & TestedKeyR;
function testedKey(x: TestedKeyX, k: `${number}`): string { return "" + (k in x) + x.length; }
function testedKeyRuns(): string { const e: TestedKeyR = {}; const a: TestedKeyX = Object.assign([7, 8], e); return testedKey(a, "1") + testedKey(a, "7"); }

function main(): string {
  return [
    numericKeyRuns(), textKeyRuns(), keyParameterRuns(), writtenKeyRuns(),
    narrowedKeyRuns(), testedKeyRuns(),
  ].join(" / ");
}
