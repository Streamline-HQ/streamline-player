import { clickInPlace, jump, mockArgs, open, prepare, target, text } from "./player-lib.mjs";

// A scene under the end credits: a small pill in place of the up next card, which fades, comes back with the controls and
// gives way to the card once only credits are left.
export { mockArgs, target };

export default async (ctx) => {
  const { app, shot, wait } = ctx;
  const out = {};
  await prepare(ctx);
  await app.addInitScript(() => {
    window.__tracks.markers.credits = [[2800, 2850], [2900, 3000]];
    window.__tracks.markers.scenes = [[2910, 2950]];
  });
  const see = async () => ({
    pill: await app.evaluate(() => { const el = document.querySelector(".slot.on .next"); return el && Number(getComputedStyle(el.parentElement).opacity) === 1 ? el.innerText.trim() : null; }),
    skip: await text(app, ".slot .skip"),
    card: await app.locator(".card.up").count(),
  });
  await open(ctx, "/player/series/1?ep=2");
  await wait(4000);

  await jump(ctx, 2810);
  await wait(500);
  out.credits = await see();
  await jump(ctx, 2860);
  await wait(500);
  out.between = await see();
  await jump(ctx, 2901);
  await wait(1000);
  out.under = await see();
  out.name = await app.locator(".slot .next").getAttribute("aria-label");
  await shot("desk-player-scene-pill");
  await wait(7000);
  out.faded = await see();
  await app.mouse.move(600, 200);
  await app.mouse.move(620, 210);
  await wait(800);
  out.back = await see();
  await shot("desk-player-scene-controls");
  await jump(ctx, 2951);
  await wait(800);
  out.after = await see();
  await shot("desk-player-scene-card");
  await app.mouse.move(600, 300);
  await jump(ctx, 2790);
  await wait(3600);
  await jump(ctx, 2920);
  await clickInPlace(ctx, app.locator(".slot .next"));
  await wait(1500);
  out.next = await app.evaluate(() => location.pathname + location.search);
  return out;
};
