import { box, format, type Box } from "@t/ov";

export { format };

/** The value itself. */
export const chosen = format;

export interface Holder {
  run: typeof format;
}

export const holder: Holder = { run: format };

/** @returns the overloaded function. */
export function returned(): typeof format {
  return format;
}

/** @param run - called at each signature. */
export function received(run: typeof format): string {
  return `${run("abc")}${run(7)}`;
}

export class Shelf {
  static shared = format;
  run: typeof format;
  constructor(run: typeof format) {
    this.run = run;
  }
}

export const boxes = box;

export const first: (value: number) => Box<number> = box;
