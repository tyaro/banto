// Pins `window.confirm` and `window.alert` to the WebView's own functions (why: native_dialogs.rs).
// Reading gives the original, writing is ignored. The setter keeps strict-mode assignment from throwing.
for (const name of ['confirm', 'alert']) {
	// Marks what we pinned ourselves: a read-only property of the function used to pin.
	const pin = Symbol.for('banto.native-dialogs.pinned');
	const mark = (f) => Object.defineProperty(f, pin, { value: name });
	const own = Object.getOwnPropertyDescriptor(window, name);
	const locked = own?.configurable === false;
	// A non-configurable but writable data property can still be assigned, so it can be repaired.
	if (locked && own.writable !== true) {
		// On a second run in the same window (navigating away from about:blank, say) our mark is there.
		if ((own.get ?? own.value)?.[pin] !== name) {
			console.error(`window.${name} was locked by someone else and cannot be pinned`);
			// Whatever it returns, `if (!confirm()) return;` might go ahead unconfirmed, and it cannot be
			// replaced. Best effort: abort the load before the page's own scripts (native_dialogs.rs).
			if (name === 'confirm') window.stop();
		}
		continue;
	}
	let fn;
	try {
		fn = window[name];
	} catch {
		// A getter that throws: handled as missing.
	}
	if (typeof fn !== 'function' || !Function.prototype.toString.call(fn).includes('[native code]')) {
		// Missing, or replaced before us (wrong registration order), so the original is gone.
		// Refuse everything rather than go ahead unconfirmed.
		console.error(`window.${name} was replaced before it could be pinned`);
		if (name === 'confirm') fn = () => false;
		else if (typeof fn !== 'function') fn = () => {};
	}
	if (name === 'confirm') {
		// Pages use a synchronous `if (!confirm()) return;`: let only the boolean `true` through.
		const native = fn;
		fn = (...args) => {
			try {
				return Reflect.apply(native, window, args) === true;
			} catch {
				return false;
			}
		};
	}
	if (locked) {
		mark(fn);
		Object.defineProperty(window, name, { value: fn, writable: false });
		continue;
	}
	const get = () => fn;
	mark(get);
	Object.defineProperty(window, name, {
		configurable: false,
		enumerable: true,
		get,
		set: () => {}
	});
}
