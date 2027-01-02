/**
 * For `vi.mock('@lucide/svelte', ...)` in a test that looks at no icon. The
 * barrel is every icon (thousands of modules): transforming it took most of
 * such a test's time, and it timed out. Any capitalised name is a stub.
 */
export function stubIcons(): Record<string, unknown> {
	const isIcon = (name: PropertyKey) => typeof name === 'string' && /^[A-Z]/.test(name);
	return new Proxy(
		{},
		{
			has: (_, name) => isIcon(name),
			get: (_, name) => (isIcon(name) ? () => {} : undefined)
		}
	);
}
