/** The date and time of a comment in the device's own format. */
let deviceFormat: Intl.DateTimeFormat | undefined;

export function deviceDateTime(iso: string): string {
	const date = new Date(iso);
	// Shown as it came rather than as "Invalid Date".
	if (Number.isNaN(date.getTime())) return iso;
	deviceFormat ??= new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	return deviceFormat.format(date);
}
