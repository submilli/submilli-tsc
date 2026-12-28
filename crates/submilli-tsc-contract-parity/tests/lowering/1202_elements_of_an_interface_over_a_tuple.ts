// result: 24 / 4a / a / 4a / 9az / 4a42
// An element by a literal index, or by a computed one, of an interface whose
// base is a tuple. INT-131 (I-207).

type ComputedOfTup = [number, string]; interface ComputedOfT extends ComputedOfTup { tag?: string }
function computedOf(t: ComputedOfT, i: number): string { return "" + t.length + t[i]; }
function computedOfRuns(): string { const t: ComputedOfTup = [4, "a"]; return computedOf(t as ComputedOfT, 0); }

type LiteralOfTup = [number, string]; interface LiteralOfT extends LiteralOfTup { tag?: string }
function literalOf(t: LiteralOfT): string { return "" + t[0] + t["1"]; }
function literalOfRuns(): string { const t: LiteralOfTup = [4, "a"]; return literalOf(t as LiteralOfT); }

type ConstantOfTup = [number, string]; interface ConstantOfT extends ConstantOfTup { tag?: string }
function constantOf(t: ConstantOfT): string { const k = 1; return "" + t[k]; }
function constantOfRuns(): string { const t: ConstantOfTup = [4, "a"]; return constantOf(t as ConstantOfT); }

type UnionOfTup = [number, string]; interface UnionOfT extends UnionOfTup { tag?: string }
function unionOf(t: UnionOfT | [string, string]): string { return "" + t[0]; }
function unionOfRuns(): string { const t: UnionOfTup = [4, "a"]; return unionOf(t as UnionOfT) + unionOf(["a", "b"]); }

type WrittenOfTup = [number, string]; interface WrittenOfT extends WrittenOfTup { tag?: string }
function writtenOf(t: WrittenOfT): string { t[0] = 9; t[1] += "z"; return "" + t[0] + t[1]; }
function writtenOfRuns(): string { const t: WrittenOfTup = [4, "a"]; return writtenOf(t as WrittenOfT); }

type PatternOfTup = [number, string]; interface PatternOfT extends PatternOfTup { tag?: string }
function patternOf(t: PatternOfT): string { const [a, b] = t; const { 0: c, length } = t; return "" + a + b + c + length; }
function patternOfRuns(): string { const t: PatternOfTup = [4, "a"]; return patternOf(t as PatternOfT); }

function main(): string {
  return [
    computedOfRuns(), literalOfRuns(), constantOfRuns(), unionOfRuns(),
    writtenOfRuns(), patternOfRuns(),
  ].join(" / ");
}
