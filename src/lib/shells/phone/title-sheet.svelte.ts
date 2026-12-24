import { getContext, setContext } from "svelte";
import type { IconName } from "#lib/ui/Icon.svelte";

export type TitleItem = {
	key: string;
	icon: IconName;
	label: string;
	sub: string;
	badge?: number;
};

export type TitleSheetSpec = {
	title: string;
	here: string;
	items: TitleItem[];
	/** Takes the focus back when the sheet closes. */
	trigger: HTMLElement | undefined;
	onpick: (key: string) => void;
	onclose: () => void;
};

const KEY = Symbol("title-sheet");

function titleSheet() {
	let spec = $state.raw<TitleSheetSpec | null>(null);
	return {
		get spec() {
			return spec;
		},
		set spec(next) {
			spec = next;
		},
	};
}

/**
 * The phone shell draws the open title menu itself, as a bottom sheet over its tab bar. Under a shell
 * that does not call this, a title menu is a dropdown. Call during component setup.
 */
export const provideTitleSheet = () => setContext(KEY, titleSheet());
/** Call during component setup. */
export const useTitleSheet = () => getContext<ReturnType<typeof titleSheet> | undefined>(KEY);
