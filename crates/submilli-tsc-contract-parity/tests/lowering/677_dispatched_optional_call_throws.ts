// throws: TypeError: b
// A failing run after a `?.` call its dispatch tests (INT-073, I-349).
type H = { at?: (i: number) => unknown };
function t(h: H): unknown { return h.at?.(1); }
function main(): number {
  throw new TypeError(String(t("abc")));
}
