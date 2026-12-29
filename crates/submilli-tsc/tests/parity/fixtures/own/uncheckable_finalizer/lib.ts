// DIA-004 own fixture (P-0406): a finalizer of a value no test tells.
export function finalizer(key: string, value: () => void): void {
  console.log(key);
}
