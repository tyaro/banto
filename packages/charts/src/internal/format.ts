/**
 * The charts' default value formats. `locale` is the chart's `locale` prop: a
 * BCP 47 string that `Intl` accepts (anything else throws `RangeError`);
 * omitted means the device's locale. A caller-supplied formatter replaces these.
 */
export function defaultNumberFormat(locale: string | undefined): (n: number) => string {
	return (n) => n.toLocaleString(locale);
}

export function defaultDateFormat(locale: string | undefined): (ms: number) => string {
	return (ms) => (Number.isFinite(ms) ? new Date(ms).toLocaleDateString(locale) : '-');
}
