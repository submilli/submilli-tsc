// result: 0
// localeCompare orders strings as a JavaScript host's collation does
// (node, ICU's root collation: a letter before its capital, before the
// next letter; an accented letter beside its base). Its sign is what a
// program reads. Upstream defect, row `locale-compare`: the back end
// compares code units.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  check("a".localeCompare("b") < 0, 1);
  check("a".localeCompare("a") === 0, 2);
  check("b".localeCompare("a") > 0, 3);
  check("a".localeCompare("B") < 0, 4);
  check("a".localeCompare("A") < 0, 5);
  check("\u00e4".localeCompare("z") < 0, 6);
  check("r\u00e9sum\u00e9".localeCompare("resume") > 0, 7);
  return failed;
}
