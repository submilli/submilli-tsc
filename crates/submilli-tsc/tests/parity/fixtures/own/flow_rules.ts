// DIA-004 own fixture (P-0789, P-0799): a case that falls through and bodies
// that end without a value.
function name(kind: number): string {
  let text = "";
  switch (kind) {
    case 1:
      text = "one";
    case 2:
      text = "two";
      break;
    default:
      return "";
  }
  return text;
}
function none(): number {
  console.log("no return");
}
function some(flag: boolean): number {
  if (flag) {
    return 1;
  }
}
function maybe(flag: boolean): number | undefined {
  if (flag) {
    return 1;
  }
}
