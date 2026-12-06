export interface Named {
  name: string;
}

export class Counter implements Named {
  name: string;
  count: number = 0;

  constructor(name: string) {
    this.name = name;
  }

  bump(): number {
    this.count = this.count + 1;
    return this.count;
  }
}
