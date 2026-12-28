/**
 * `backdrop-filter` の書き方の検査（conventions §9）。`scripts/verify-architecture.mjs` の
 * rule `backdrop-filter-order` が使う小さな純粋関数。
 *
 * 本番ビルドの圧縮（Vite の既定の lightningcss）は、同じ規則の中で `-webkit-backdrop-filter` が無印より
 * **後ろ**にあると無印を捨てる。Chromium と Firefox は `-webkit-` を読まないので、ぼかしが消える。
 * `-webkit-` を先、無印を後ろに書けば両方残る。CSS の本文（`.svelte` の `<style>` の中身か `.css`）を受け取り、
 * 違反した宣言の位置を返す:
 *
 * - `after-standard`: `-webkit-` が、同じ規則の無印より後ろにある。
 * - `no-standard`: `-webkit-` だけがある。
 *
 * 無印だけの規則は違反にしない（圧縮のときに `-webkit-` が足される）。`@supports` の条件とコメントは見ない。
 */
import { blankComments } from './raw-dimensions.mjs';

const DECLARATION = /^\s*(-webkit-)?backdrop-filter\s*:/i;

/** @returns {{ line: number, kind: 'after-standard' | 'no-standard' }[]} */
export function findBackdropFilterOrder(css) {
	const src = blankComments(css);
	const hits = [];
	const open = () => ({ standard: false, prefixed: [] });
	const stack = [open()];
	const close = (block) => {
		if (!block.standard)
			for (const line of block.prefixed) hits.push({ line, kind: 'no-standard' });
	};
	let start = 0;
	let quote = '';
	let parens = 0;
	const declaration = (end) => {
		const text = src.slice(start, end);
		const match = DECLARATION.exec(text);
		if (!match) return;
		const block = stack[stack.length - 1];
		if (!match[1]) {
			block.standard = true;
			return;
		}
		const line = src.slice(0, start + text.search(/\S/)).split('\n').length;
		if (block.standard) hits.push({ line, kind: 'after-standard' });
		else block.prefixed.push(line);
	};
	for (let i = 0; i < src.length; i++) {
		const c = src[i];
		if (c === '\\') i++;
		else if (quote) {
			if (c === quote) quote = '';
		} else if (c === '"' || c === "'") quote = c;
		else if (c === '(') parens++;
		else if (c === ')') parens--;
		else if (parens > 0) continue;
		else if (c === '{') {
			stack.push(open());
			start = i + 1;
		} else if (c === ';') {
			declaration(i);
			start = i + 1;
		} else if (c === '}') {
			declaration(i);
			if (stack.length > 1) close(stack.pop());
			start = i + 1;
		}
	}
	return hits.sort((a, b) => a.line - b.line);
}
