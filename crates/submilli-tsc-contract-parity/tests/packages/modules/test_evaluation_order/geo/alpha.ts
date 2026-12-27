import { log } from "@t/log";
import { bump } from "./shared";

export const a: number = bump();

for (let i = 0; i < 2; i++) {
  log(`alpha${i}`);
}
