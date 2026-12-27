// result: 77777 78888 78833 78433 78439 18439 18449 18649 18645 plain plain plain 2 2
import { First, Second } from "@test/base";
import { Fourth, Third } from "@test/mid";

class Fifth extends Fourth {
  static all(): string {
    const plain = Fourth.plain;
    return `${plain()} ${this.plain()} ${super.plain()} ${Fourth.k} ${super.k}`;
  }

  static write(): void {
    super.s = 30;
    super.s += 1;
  }
}

function main(): string {
  const seen: string[] = [];
  const note = (): void => {
    seen.push(`${First.s}${Second.s}${Third.s}${Fourth.s}${Fifth.s}`);
  };
  note();
  Second.bump();
  note();
  Fourth.put(3);
  note();
  Third.put(4);
  note();
  Fifth.s = 9;
  note();
  First.s = 1;
  note();
  Fourth.s++;
  note();
  [Third.s] = [6];
  note();
  Fifth.write();
  note();
  return `${seen.join(" ")} ${Fifth.all()}`;
}
