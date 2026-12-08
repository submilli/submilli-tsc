// result: 17 -1 3 9
import { callI, pk, t, type I } from "@test/lib";

function main(): string {
  const withM: I = { m: (): number => 17 };
  const without: I = {};
  return `${callI(withM)} ${callI(without)} ${t("a-x")} ${pk().a}`;
}
