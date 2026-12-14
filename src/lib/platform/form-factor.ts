export const PHONE_MAX_SHORT_SIDE = 600;

export const isPhoneSize = (width: number, height: number) =>
	Math.min(width, height) < PHONE_MAX_SHORT_SIDE;

export type Size = { width: number; height: number };

/**
 * The size the shell is chosen from. Two things shrink the webview without the device changing:
 * Android lays it out at the picture-in-picture window's size, and an on-screen keyboard can take
 * its height. Either would turn a tablet into a phone, so the size from before stands. A keyboard
 * only takes height, so a width that moves while a field is focused is a real change.
 */
export function shellSize(
	last: Size | null,
	now: Size,
	state: { pip: boolean; typing: boolean },
): Size {
	if (!last) return now;
	if (state.pip) return last;
	if (state.typing && now.width === last.width && now.height < last.height) return last;
	return now;
}
