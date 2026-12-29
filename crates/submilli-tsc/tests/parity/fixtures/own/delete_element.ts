// DIA-004 own fixture (P-0384): `delete` of what is not an optional property.
function drop(xs: number[], i: number): void {
  delete xs[i];
}
