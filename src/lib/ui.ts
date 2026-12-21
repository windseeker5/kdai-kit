const paint = (code: number) => (s: string) => (process.stdout.isTTY ? `\x1b[${code}m${s}\x1b[0m` : s);
export const cyan = paint(36);
export const green = paint(32);
export const yellow = paint(33);
export const red = paint(31);

export const step = (s: string) => console.log(`\n${cyan(`==> ${s}`)}`);
export const ok = (s: string) => console.log(`    ${green("OK")}  ${s}`);
export const warn = (s: string) => console.log(`    ${yellow("!!")}  ${s}`);
export const fail = (s: string) => console.log(`    ${red("XX")}  ${s}`);
