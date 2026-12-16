/**
 * PROTOTYPE (#1266 stage 1). Adds a runtime override hook to every message
 * function Paraglide generates, so no call site changes. `mode`:
 *   - 'off'  : Paraglide's output untouched (baseline)
 *   - 'hook' : the hook first, the compiled text as the fallback
 *   - 'dict' : no compiled text at all; every text comes from a dictionary
 *              loaded at run time (the alternative ADR-0044 compares with)
 */
export type MessageOverridesMode = 'off' | 'hook' | 'dict';

const MESSAGE_MODULE = /\/src\/lib\/paraglide\/messages\/(?!_index)[^/]+\.js$/;
const LOCALE_LINE =
	/^([ \t]*)const locale = experimentalStaticLocale \?\? options\.locale \?\? getLocale\(\);?[ \t]*$/m;
const EXPORT_LINE = /export \{ (\w+) as ("(?:[^"\\]|\\.)+") \}/;

export function messageOverrides(mode: MessageOverridesMode) {
	return {
		name: 'banto:message-overrides',
		transform(code: string, id: string) {
			const file = id.split('?')[0].replaceAll('\\', '/');
			if (mode === 'off' || !MESSAGE_MODULE.test(file)) return;
			const exported = EXPORT_LINE.exec(code);
			const line = LOCALE_LINE.exec(code);
			// A changed compiler output must stop the build, not drop the feature.
			if (!exported || !line) {
				throw new Error(`[banto:message-overrides] unexpected Paraglide output: ${file}`);
			}
			const [, fn, key] = exported;
			const importLine = `import { overrideMessage as $o } from '../../banto/messageOverrides.ts';\n`;
			if (mode === 'dict') {
				return {
					code: `${importLine}const ${fn} = (i, o) => $o(${key}, i, o?.locale) ?? ${key};\n${exported[0]};`,
					map: null
				};
			}
			const inputs = /\(\(i, options = \{\}\) => \{/.test(code) ? 'i' : 'undefined';
			return {
				code:
					importLine +
					code.replace(
						line[0],
						() =>
							`${line[1]}const custom = $o(${key}, ${inputs}, options.locale);\n` +
							`${line[1]}if (custom !== undefined) return custom;\n${line[0]}`
					),
				map: null
			};
		}
	};
}
