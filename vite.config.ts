import { readFileSync } from "node:fs";
import { paraglideVitePlugin } from "@inlang/paraglide-js";
import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import { defaultClientConditions, defineConfig } from "vite";
import { chromium87 } from "./dev/chromium87-css.ts";

// `cargo tauri android|ios dev` sets this to the host's LAN address: the app on
// the device loads the dev server over the network, not from localhost.
const host = process.env.TAURI_DEV_HOST;

// The target is fixed at build time: Tauri sets TAURI_ENV_PLATFORM, a plain Vite build leaves it unset.
// package.json's `#platform` import resolves to native.ts under the "native" condition, web.ts otherwise.
const native = !!process.env.TAURI_ENV_PLATFORM;
// The webOS and Tizen packages run from file://, where the path is the install folder: the route
// lives in the hash instead (`task build:webos`, `build:tizen`).
const tvPackage = process.env.TV_PACKAGE === "1";

const csp: NonNullable<Parameters<typeof sveltekit>[0]>["csp"] = !native
	? {
			mode: "hash",
			directives: {
				"default-src": ["self"],
				// libass, which draws styled subtitles, is WebAssembly.
				"script-src": ["self", "wasm-unsafe-eval"],
				"worker-src": ["self"],
				"style-src": ["self", "unsafe-inline"],
				"img-src": ["self", "https:", "http:", "data:", "blob:"],
				"media-src": ["self", "https:", "http:", "blob:"],
				"connect-src": ["self", "https:", "http:"],
				"font-src": ["self", "data:"],
				"object-src": ["none"],
				"base-uri": ["self"],
				"form-action": ["self"],
			},
		}
	: undefined;

// Each client releases on its own version line (.taskfiles/release.yaml). The
// Tauri CLI sets TAURI_ENV_PLATFORM for the build it runs; a web build has none.
const readJson = (path: string) => JSON.parse(readFileSync(path, "utf8"));
const tauriPlatform = process.env.TAURI_ENV_PLATFORM;
const version =
	tauriPlatform === undefined
		? readJson("package.json").version
		: tauriPlatform === "android"
			? readJson("src-tauri/tauri.android.conf.json").version
			: /^version = "(.+)"$/m.exec(readFileSync("src-tauri/Cargo.toml", "utf8"))?.[1];

export default defineConfig({
	define: { "import.meta.env.VITE_APP_VERSION": JSON.stringify(version) },
	envPrefix: ["VITE_", "TAURI_ENV_"],
	plugins: [
		// Same strategy as `pnpm check` and as Streamline: the Settings choice, else the TV's language.
		paraglideVitePlugin({
			project: "./project.inlang",
			outdir: "./src/lib/paraglide",
			strategy: ["localStorage", "preferredLanguage", "baseLocale"],
			isServer: "false",
		}),
		// Vite points at a built file with `import.meta.ROLLDOWN_FILE_URL_<id>`, resolved as the chunk
		// renders. For the TV packages' inline bundle, an iife, Kit defines `import.meta` as `{}` before
		// that, so nothing resolves it and every `?url` import and bundled worker is `undefined`. The
		// page that inlines the bundle sits at the build's root: the file is resolved against it.
		{
			name: "iife-file-urls",
			renderChunk(code: string, _chunk: unknown, opts: { format: string }) {
				if (opts.format !== "iife") return null;
				// An id is letters, digits, `_` and `$`. Vite adds `_<24 hex digits>` for an import with a
				// query or fragment to put back on the URL, which only Vite can read.
				const next = code.replace(
					/\{\}\.ROLLDOWN_FILE_URL_([\w$]+?)(_[0-9a-f]{24})?(?![\w$])/g,
					(_: string, ref: string, extra?: string) => {
						if (extra) this.error(`iife-file-urls cannot keep the query or fragment of ${ref}`);
						return `new URL(${JSON.stringify(`./${this.getFileName(ref)}`)},document.baseURI).href`;
					},
				);
				return next === code ? null : { code: next, map: null };
			},
		},
		// Kit refuses page options under hash routing, where nothing renders on a server anyway:
		// the root layout's `ssr = false` goes for the TV packages.
		tvPackage && {
			name: "tv-package-page-options",
			enforce: "pre" as const,
			resolveId: (source: string) =>
				source === "./page-options.ts" ? "\0no-page-options" : undefined,
			load: (id: string) => (id === "\0no-page-options" ? "export {};" : undefined),
		},
		sveltekit({
			// Tauri serves files, not a Node server: an SPA with one fallback page.
			adapter: adapter({ fallback: "index.html" }),
			paths: { base: (process.env.BASE_PATH ?? "") as "" | `/${string}` },
			router: tvPackage ? { type: "hash" } : undefined,
			csp,
		}),
	],
	resolve: { conditions: native ? ["native", ...defaultClientConditions] : undefined },
	// The oldest engine shipped to: webOS 22 TVs run Chromium 87.
	build: { target: "chrome87", cssTarget: "chrome87" },
	css: { postcss: { plugins: [chromium87] } },
	// One script with no imports: the TV packages start jassub's worker as a classic one
	// (src/lib/platform/shaka.ts).
	worker: { format: "iife" },
	clearScreen: false,
	server: {
		port: 1420,
		strictPort: true,
		host: host || false,
		hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
		watch: { ignored: ["**/src-tauri/**", "**/engine/**"] },
	},
});
