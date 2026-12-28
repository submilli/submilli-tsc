// result: 0
import { format as own } from "@t/ov";
import { boxes, chosen, first, format, holder, received, returned, Shelf, type Holder } from "@t/re";

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

function main(): string {
  check(1, format === own && chosen === own && holder.run === own);
  check(2, chosen("abc") === 3 && chosen(1) === "#1");
  check(3, returned()("ab") === 2 && returned()(2) === "#2");
  check(4, received(own) === "3#7");
  const mine: Holder = { run: own };
  check(5, mine.run(3) === "#3" && holder.run("a") === 1);
  check(6, new Shelf(own).run("abcd") === 4 && Shelf.shared(5) === "#5");
  check(7, boxes("b").value === "b" && boxes(1, 2)[0]!.value === 1);
  check(8, first(8).value === 8);
  return String(failed);
}
