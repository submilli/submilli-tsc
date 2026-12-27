// result: ph 1 4 | px 5 6 | plain b! s | middle 1 1 | middle! 7 7 | 9 9 top again mine
import { Last, Lower, Seen, Shown, Top, Under, Upper } from "@test/base";

class Mine extends Shown {
  static use(): string {
    return `${Shown.prot()} ${this.s} ${super.half}`;
  }
}

class Below extends Lower {
  static use(): string {
    return `${Lower.label} ${this.count} ${super.count}`;
  }
}

class Own extends Under {
  static override label: string | undefined = "mine";
}

function counts(): string {
  const before = Below.use();
  Lower.put();
  const after = Below.use();
  Below.level = 8;
  Lower.level++;
  return `${before} | ${after} | ${Top.level} ${Below.level} ${Upper.label} ${Under.label} ${Own.label}`;
}

function main(): string {
  const before = Mine.use();
  Shown.s += 4;
  Shown.tag = "x";
  Shown.reset();
  Last.tag += "!";
  return `${before} | ${Mine.use()} | ${Last.plain()} ${Last.me()} ${Seen.me()} | ${counts()}`;
}
