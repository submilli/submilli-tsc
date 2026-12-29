// DIA-004 own fixture (P-0699): a thrown value that is no `Error`.
function fail(code: number): never {
  throw code;
}
