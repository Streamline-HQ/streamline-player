// node dev/tv-package-paths.ts — makes build/index.html load from wherever it sits, for the TV
// packages run from file://. Kit writes the page as an SPA fallback, which always gets absolute
// paths. Inline scripts' CSP hashes follow their new text.
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const FILE = "build/index.html";
const sha = (body: string) => `'sha256-${createHash("sha256").update(body).digest("base64")}'`;

// Inline scripts are set aside first, so the page rewrites below cannot reach into their text, and
// go back through functions: a script's `$'` or `$&` would expand in a replacement string.
const scripts: string[] = [];
const hashes = new Map<string, string>();
let html = readFileSync(FILE, "utf8").replace(
	/<script>([\s\S]*?)<\/script>/g,
	(_: string, body: string) => {
		const relative = body.replaceAll('import("/', 'import("./');
		hashes.set(sha(body), sha(relative));
		scripts.push(relative);
		return `<script>\0${scripts.length - 1}\0</script>`;
	},
);
html = html.replace(/\b(src|href)="\/(?!\/)/g, '$1="./');
// Inlined CSS keeps the url()s Vite wrote for its own file in _app/immutable/assets/; from the
// page they resolve three folders too high, and every font fails to load.
html = html.replace(/<style>([\s\S]*?)<\/style>/g, (_: string, css: string) => {
	const fixed = css.replace(
		/url\((?![a-z]+:|\/|#)([^)]*)\)/g,
		(_url: string, ref: string) =>
			`url(.${new URL(ref, "file:///_app/immutable/assets/").pathname})`,
	);
	return `<style>${fixed}</style>`;
});
// webOS gives a packaged app an origin of its own (file://<app id>-webos) that no file:// URL
// matches: 'self' refuses every chunk and stylesheet, and the screen stays black. `file:` admits
// the install folder's.
html = html.replace(
	/(<meta http-equiv="content-security-policy" content=")([^"]*)/,
	(_: string, tag: string, policy: string) => {
		let next = policy.replaceAll("'self'", "'self' file:");
		for (const [from, to] of hashes) next = next.replaceAll(from, to);
		return tag + next;
	},
);
html = html.replace(
	/<script>\0(\d+)\0<\/script>/g,
	(_: string, i: string) => `<script>${scripts[Number(i)]}</script>`,
);
writeFileSync(FILE, html);
