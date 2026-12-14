import { checkNow, installNow, update } from "#lib/core/update.svelte.ts";
import { m as i18n } from "#lib/paraglide/messages.js";

export function updateStatus(): string {
	const found = update.found;
	if (!found) return i18n.settings_update_none();
	if (update.phase === "downloading")
		return i18n.settings_update_downloading({
			percent: Math.round((update.bytes / found.size) * 100),
		});
	if (update.phase === "failed") return i18n.update_failed();
	return i18n.update_available({ version: found.version });
}

export const updateAction = (): { label: string; run: () => Promise<void> } =>
	update.found
		? { label: i18n.update_install(), run: installNow }
		: { label: i18n.settings_update_check(), run: checkNow };
