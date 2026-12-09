// result: 4
// Row `missing-read-storage` (INT-141): a module-level binding whose type
// names `undefined`, which TypeScript narrows to `T` by its initializer,
// takes a missing value as `undefined`, and its later read is checked
// (it threw at the initialization before, D-768).
const XS: number[] = [];
const T: number | undefined = XS[5];
const R: number = T ?? 4;
function main(): number {
  return R;
}
