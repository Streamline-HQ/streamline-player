import { goto as kitGoto } from "$app/navigation";
import { asset, resolve } from "$app/paths";

const prefix = () => resolve("/").replace(/\/$/, "");

/** `goto` for app paths such as `/detail/movies/3`: the base path is added here, as Kit 3 does not. */
export const goto = (path: string, opts?: Parameters<typeof kitGoto>[1]) =>
	kitGoto(`${prefix()}${path}`, opts);

/** `location.pathname` without the base path, as the routes spell it; the hash's path under hash routing. */
export const appPath = () => {
	const base = prefix();
	if (base === "#") return location.hash.slice(1).split("?")[0] || "/";
	const { pathname } = location;
	return pathname.startsWith(`${base}/`) || pathname === base
		? pathname.slice(base.length) || "/"
		: pathname;
};

/**
 * A route's query, as `appPath` is its path. Under hash routing it lives in the hash
 * (`#/player/series/3?ep=7`), and Kit leaves `url.search` empty. Takes `page.url`, so a
 * `$derived` reading it follows navigations.
 */
type Query = Pick<URLSearchParams, "get" | "getAll" | "has">;
export const appQuery = (url: { hash: string; searchParams: Query }): Query => {
	if (prefix() !== "#") return url.searchParams;
	const query = url.hash.split("#")[1]?.split("?")[1] ?? "";
	return new URLSearchParams(query);
};

export const staticUrl = (file: Parameters<typeof asset>[0]) => asset(file);
