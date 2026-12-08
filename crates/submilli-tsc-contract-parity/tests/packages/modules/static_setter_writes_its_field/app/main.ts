// result: 1 3
import { Settings } from "@test/lib";

function main(): string {
  const before = Settings.level;
  Settings.named = "abc";
  return `${before} ${Settings.level}`;
}
