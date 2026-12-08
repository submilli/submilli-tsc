// throws: MissingValueError: index 5 is out of range for `XS` (length 0); use `XS[5] ?? …` or `XS.at(5)`
// Row `missing-value` (INT-010, D-768): a module-level binding whose
// type names `undefined`, which TypeScript narrows to `T` by its
// initializer, takes no missing value: the read throws at the
// initialization, until row `missing-read-storage` (INT-141).
const XS: number[] = [];
const T: number | undefined = XS[5];
const R: number = T ?? 4;
function main(): number {
  return R;
}
