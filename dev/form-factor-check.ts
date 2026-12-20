// node dev/form-factor-check.ts
import { strictEqual as eq, deepStrictEqual as same } from "node:assert";
import { isPhoneSize, shellSize } from "../src/lib/platform/form-factor.ts";

eq(isPhoneSize(390, 844), true);
eq(isPhoneSize(844, 390), true);
eq(isPhoneSize(375, 667), true);
eq(isPhoneSize(599, 900), true);
eq(isPhoneSize(600, 900), false);
eq(isPhoneSize(834, 1194), false);
eq(isPhoneSize(1194, 834), false);
eq(isPhoneSize(1280, 800), false);
eq(isPhoneSize(500, 1200), true);

const tablet = { width: 1280, height: 800 };
const idle = { pip: false, typing: false };
same(shellSize(null, tablet, idle), tablet);
// Picture-in-picture: the window's size is not the device's.
same(shellSize(tablet, { width: 400, height: 225 }, { pip: true, typing: false }), tablet);
same(shellSize(tablet, { width: 400, height: 225 }, idle), { width: 400, height: 225 });
// A keyboard takes height only, and gives it back.
const typing = { pip: false, typing: true };
same(shellSize(tablet, { width: 1280, height: 400 }, typing), tablet);
same(shellSize(tablet, { width: 1280, height: 800 }, typing), tablet);
same(shellSize(tablet, { width: 1280, height: 400 }, idle), { width: 1280, height: 400 });
// A rotation or a split screen while a field is focused is a real change.
same(shellSize(tablet, { width: 800, height: 880 }, typing), { width: 800, height: 880 });
same(shellSize(tablet, { width: 500, height: 800 }, typing), { width: 500, height: 800 });
eq(isPhoneSize(1280, 400), true);

console.log("form-factor-check: ok");
