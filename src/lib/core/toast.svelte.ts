const SHORT_MS = 2600;
const LONG_MS = 3800;
/** Long enough to read the toast and reach its button. */
const ACTION_MS = 6000;
const FADE_MS = 200;

type Current = {
	title: string;
	text: string;
	icon: "check" | "wifi" | "wifi-off" | "cpu" | "gauge";
	warning: boolean;
	leaving: boolean;
	/** One thing to do about what the toast says, such as undoing it. A TV toast has no button. */
	action?: { label: string; onclick: () => void };
};

let current = $state<Current | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;

export const activeToast = () => current;

/** Takes the toast away at once, as its own button does. */
export function dismissToast() {
	clearTimeout(timer);
	current = null;
}

export function toast(
	title: string,
	{
		text = "",
		icon = "check",
		warning = false,
		action,
	}: {
		text?: string;
		icon?: Current["icon"];
		warning?: boolean;
		action?: Current["action"];
	} = {},
) {
	clearTimeout(timer);
	current = { title, text, icon, warning, leaving: false, action };
	timer = setTimeout(
		() => {
			if (current) current.leaving = true;
			timer = setTimeout(() => (current = null), FADE_MS);
		},
		action ? ACTION_MS : text ? LONG_MS : SHORT_MS,
	);
}
