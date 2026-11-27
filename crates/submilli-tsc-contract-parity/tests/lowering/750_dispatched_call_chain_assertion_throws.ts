// throws: TypeError
// A `?.` call its dispatch tests, then `!` of its value (INT-084, D-502,
// I-394): where the function gives `undefined`, the `!` throws a
// `TypeError` (O-42; JavaScript throws one at the member read).
type H = { at?: (i: number) => string | undefined };
function asserted(h: H): number {
  return h.at?.(1)!.length ?? 0;
}
function main(): number {
  return asserted({ at: () => undefined });
}
