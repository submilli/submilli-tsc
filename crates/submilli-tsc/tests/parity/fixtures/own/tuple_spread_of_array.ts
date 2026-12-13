// DIA-007 own fixture (P-0455, P-0458): a tuple literal that spreads an
// array, whose length the tuple's type cannot know.
declare const xs: number[];
const pair: [number, number] = [...xs];
