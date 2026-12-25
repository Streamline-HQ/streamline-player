// A scene under the end credits on the TV: the pill shows by itself, fades, comes back with any key, takes focus only when
// the viewer goes to it, and gives way to the up next card.
export default async ({ app, shot, wait, key, focused }) => {
  const r = {};
  await app.addInitScript(() => {
    window.__fakeDuration = 3000;
    window.__tracks = { markers: { intro: null, credits: [[2900, 3000]], scenes: [[2910, 2950]] } };
  });
  const jump = async (s) => {
    await app.evaluate((at) => { const p = window.__fake.p; p.pos = at; window.__fake.send("position", { position: at, buffered: at, duration: p.dur }); }, s);
    await wait(500);
  };
  const see = () => app.evaluate(() => ({ pill: !!document.querySelector(".slot.tv.on"), card: !!document.querySelector(".sl-upnext") }));
  await app.goto("http://localhost:1420/player/series/1?ep=2");
  await wait(3000);
  for (let i = 0; i < 50 && !(await app.evaluate(() => window.__fake.p.playing && window.__fake.p.dur > 0)); i++) await app.waitForTimeout(100);
  await wait(7000);
  await jump(2901);
  r.start = [await see(), await focused()];
  await shot("scene-pill");
  await wait(7000);
  r.faded = await see();
  await key("ArrowRight");
  r.key = await see();
  await jump(2920);
  await key("ArrowUp");
  for (let i = 0; i < 6 && !(await focused())?.startsWith("Next episode, "); i++) await key("ArrowUp");
  r.focus = await focused();
  await shot("scene-focus");
  await jump(2951);
  r.after = await see();
  await shot("scene-card");
  await jump(2920);
  await app.evaluate(() => document.querySelector(".slot.tv .next").focus());
  await key("Enter");
  await wait(1500);
  r.next = await app.evaluate(() => location.pathname + location.search);
  return r;
};
