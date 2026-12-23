// node --import ./dev/controller-check/register.mjs dev/back-check.ts
import { deepStrictEqual, strictEqual as eq } from "node:assert";

const { claimBack, useBack } = await import("../src/lib/ui/back.svelte.ts");

const closed: string[] = [];
claimBack(() => closed.push("no port"))();

const system = new Set<() => void>();
const press = () => {
	for (const cb of [...system]) cb();
	return system.size > 0;
};
useBack(async (cb) => {
	system.add(cb);
	return () => system.delete(cb);
});
const settle = () => new Promise((r) => setTimeout(r));

eq(press(), false);

const sheet = claimBack(() => closed.push("sheet"));
const menu = claimBack(() => closed.push("menu"));
eq(system.size, 1);
eq(press(), true);
menu();
press();
deepStrictEqual(closed, ["menu", "sheet"]);
sheet();
sheet();
await settle();
eq(press(), false);

// A layer under the top one goes away first.
const under = claimBack(() => closed.push("under"));
const over = claimBack(() => closed.push("over"));
under();
press();
eq(closed.at(-1), "over");
// The next one opens before the system has let go of the listener.
over();
const next = claimBack(() => closed.push("next"));
await settle();
eq(system.size, 1);
press();
eq(closed.at(-1), "next");
next();
await settle();
eq(system.size, 0);
