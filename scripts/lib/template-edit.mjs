/**
 * テンプレート編集エンジン（improvement-plan-2026-07.md P2-1 / P4-9）。
 *
 * `scripts/rename.mjs`（名称・識別子の一括書き換え）と
 * `scripts/scaffold.mjs`（プリセット＝オプション資産の削除）が共有する、
 * 「現在値を読んでから書き換える・再実行安全・`--dry-run` 対応・見つからない
 * パターンは明示的に失敗」というファイル編集の規律をここに一本化する。
 * 依存を足さない文化（conventions §3 / ADR-0002）に従い Node 標準のみ。
 *
 * 契約（`edit` コールバックの戻り値）:
 *   - `null`      … 既に目的の状態（再実行・適用済み）。スキップとして報告。
 *   - `undefined` … 期待したパターンが見つからない。明示的な失敗として報告。
 *   - 文字列      … 書き換え後の新しい内容。
 *
 * 削除系（`dropBlock` / `cut` / `cutToEnd`）の `null` は「適用済み」と
 * 「アンカーのずれ」を区別できないので、呼び出し側は `editRemoval()` を通し、
 * `beginStep()` で渡した工程の印（その工程が消すファイル）で振り分ける
 * （印がまだ在る＝初回適用なら `null` も失敗）。
 *
 * `createEditor()` は変更ログ（`changes`）と失敗数（`failures`）を閉じ込めた
 * エディタを返す。呼び出し側は `report()` で結果を出力し、`failures > 0` なら
 * 非0終了する（テンプレートの構造が変わったことの検出）。
 */
import fs from 'node:fs';
import path from 'node:path';

/**
 * `s` 中の `from` 全出現を `to` に置換。0件なら `undefined`（失敗）、
 * `from === to` なら `null`（適用済み）。
 */
export function replaceAll(s, from, to) {
	if (from === to) return null;
	if (!s.includes(from)) return undefined;
	return s.split(from).join(to);
}

/**
 * 削除系エディット向けの純関数: `block` を丸ごと取り除く。
 * `block` が既に無ければ `null`（適用済み＝再実行安全）を返す。削除は
 * `removeFile`/`removeDir` と同じく「既に消えていれば静かにスキップ」する冪等
 * 操作なので、見つからない＝適用済みとして扱う（`replaceAll` の「見つからない
 * ＝失敗」とは意図的に区別する）。ただし `null` は「アンカーのずれ」とも
 * 区別できないので、エディタからは `editRemoval()` を通して使う（初回適用では
 * 失敗に読み替わる。`cut` / `cutToEnd` の `null` も同じ）。
 */
export function dropBlock(s, block) {
	if (!s.includes(block)) return null;
	return s.split(block).join('');
}

/**
 * 削除系エディット向けの純関数: `start` から `end`（両端含む）までの連続領域を
 * 丸ごと取り除く。短い一意なアンカーだけで巨大なブロックを消せるので、資産の
 * 配線（章立てされた script/markup/CSS ブロック）除去に向く。
 * - `start` が無ければ `null`（適用済み＝再実行安全）。
 * - `start` はあるが `start` 以降に `end` が無ければ `undefined`（構造が
 *   変わった＝明示的失敗）。
 */
export function cut(s, start, end) {
	const i = s.indexOf(start);
	if (i === -1) return null;
	const j = s.indexOf(end, i + start.length);
	if (j === -1) return undefined;
	return s.slice(0, i) + s.slice(j + end.length);
}

/**
 * 削除系エディット向けの純関数: `marker` の最初の出現から**ファイル末尾まで**を
 * 丸ごと取り除く。ファイル末尾に付く章末セクション（独自の付録的ブロック）を
 * EOF ごと消すのに向く。結果は必ず単一の改行で終える（rustfmt/prettier 整合）。
 * - `marker` が無ければ `null`（適用済み＝再実行安全。`cut`/`dropBlock` と同じ
 *   「見つからない＝適用済み」規約。`replaceAll` の「見つからない＝失敗」とは
 *   意図的に区別する）。
 * - `marker` があれば、その手前までを残し末尾の空白を単一改行に整えて返す。
 */
export function cutToEnd(s, marker) {
	const i = s.indexOf(marker);
	if (i === -1) return null;
	return s.slice(0, i).replace(/\s+$/, '') + '\n';
}

/**
 * 削除・置換の結果を prettier の整形（リポジトリの `.prettierrc.json`: タブ・幅 100・
 * trailingComma none）に寄せる、縫い目の後始末。区画やトークンを文字列で外すと、
 * 空行の二重化・ブロック末尾の空行・最後の要素の後ろに残ったカンマ・短くなって 1 行に
 * 収まるのに折れたままの文字列配列/ユニオンが残り、生成先が `prettier --check` に通らない。
 * 整形済みのファイルには起き得ない形だけを直すので、縫い目のないところには触れない。
 * 対象は prettier が整形する拡張子（.ts/.js/.mjs/.svelte/.css）だけ（Rust 等には当てない。
 * rustfmt は末尾カンマを要る）。
 * @param {string} relPath
 * @param {string} text
 */
export function tidyForPrettier(relPath, text) {
	if (!/\.(?:ts|js|mjs|svelte|css)$/.test(relPath)) return text;
	if (!/\.(?:ts|js|mjs|svelte)$/.test(relPath)) return tidyText(text, relPath);
	// template literal の中は文字列の値なので、後処理（空行・カンマ・配列の 1 行化）で変えない。
	// 改行を含まない目印に置き換えてから整え、終わったら元へ戻す。異常なら入力をそのまま返す。
	if (text.includes('\0')) return text;
	const found = extractTemplateLiterals(text);
	if (!found) return text;
	if (found.literals.length === 0) return tidyText(text, relPath);
	let restored = tidyText(found.masked, relPath);
	for (let i = found.literals.length - 1; i >= 0; i--) {
		const mark = `\0T${i}\0`;
		const at = restored.indexOf(mark);
		if (at === -1 || restored.indexOf(mark, at + 1) !== -1) return text;
		restored = restored.slice(0, at) + found.literals[i] + restored.slice(at + mark.length);
	}
	return restored.includes('\0') ? text : restored;
}

/** この後に来る `/` は割り算ではなく正規表現リテラルになるキーワード。 */
const REGEX_PRECEDING_KEYWORDS = new Set([
	'typeof',
	'return',
	'void',
	'delete',
	'in',
	'of',
	'instanceof',
	'new',
	'case',
	'do',
	'else',
	'yield',
	'await',
	'throw'
]);

/**
 * `text` の template literal（バッククォートの文字列。`${ }` の中身ごと）を、改行を含まない
 * 目印 `\0T<番号>\0` に置き換えた文字列と、元の断片の一覧を返す。小さな手書きのスキャナで、
 * `//` 行コメント・ブロックコメント・`'` `"` の文字列（エスケープ考慮、改行で打ち切り）を飛ばし、
 * バックスラッシュのエスケープと `${ }` の入れ子（括弧の深さ・中の文字列・入れ子の
 * template literal）を数える。正規表現リテラルは `${ }` の中だけ見分ける（`skipExpr`）。閉じが見つからないなどの異常は
 * `null`（呼び出し側は後処理を諦める）。
 * @param {string} text
 * @returns {{ masked: string, literals: string[], ranges: [number, number][] } | null}
 */
function extractTemplateLiterals(text) {
	const n = text.length;
	const literals = [];
	/** @type {[number, number][]} */
	const ranges = [];
	let masked = '';
	let last = 0;
	// 引用符の文字列を飛ばした次の位置（改行で打ち切る。マークアップの `don't` で迷子にならないため）。
	const skipQuoted = (start, q) => {
		for (let i = start + 1; i < n; i++) {
			if (text[i] === '\\') i++;
			else if (text[i] === q || text[i] === '\n') return i + 1;
		}
		return n;
	};
	const skipLine = (start) => {
		const e = text.indexOf('\n', start);
		return e === -1 ? n : e;
	};
	// i は開きのバッククォートの位置。閉じのバッククォートの次の位置を返す（異常は -1）。
	const skipTemplate = (start) => {
		for (let i = start + 1; i < n; i++) {
			const c = text[i];
			if (c === '\\') i++;
			else if (c === '`') return i + 1;
			else if (c === '$' && text[i + 1] === '{') {
				i = skipExpr(i + 2);
				if (i === -1) return -1;
				i--;
			}
		}
		return -1;
	};
	// `${` の次の位置から、対応する `}` の次の位置を返す（異常は -1）。
	const skipExpr = (start) => {
		let depth = 1;
		let i = start;
		while (i < n) {
			const c = text[i];
			if (c === '{') depth++;
			else if (c === '}' && --depth === 0) return i + 1;
			else if (c === "'" || c === '"') {
				i = skipQuoted(i, c);
				continue;
			} else if (c === '`') {
				i = skipTemplate(i);
				if (i === -1) return -1;
				continue;
			} else if (c === '/' && text[i + 1] === '/') {
				i = skipLine(i);
				continue;
			} else if (c === '/' && text[i + 1] === '*') {
				const e = text.indexOf('*/', i + 2);
				if (e === -1) return -1;
				i = e + 2;
				continue;
			} else if (c === '/') {
				// `${ }` の中の `/` を、直前（空白を除く）の字句で見分ける。
				// - 正規表現リテラル: 先頭・演算子・開き括弧・区切り、または `typeof` `return` などの
				//   キーワードの後。正規表現の中の `}` や引用符で範囲を取り違えないよう、閉じの `/` まで
				//   （文字クラス・エスケープ考慮）飛ばす。行の中で閉じないなら諦める。
				// - 割り算: キーワードでない識別子・数字・`]`・引用符の後。
				// - それ以外（`)` の後は `if (x) /re/` もありうる・コメントの直後など）は見分けられない
				//   ので諦める（安全側。後処理をしないだけで、値は変えない）。
				let k = i - 1;
				while (k >= start && /\s/.test(text[k])) k--;
				let regex = k < start || '(,=:[!&|?{};+-*%<>~^'.includes(text[k]);
				if (!regex) {
					if (/[\w$]/.test(text[k])) {
						let w = k;
						while (w > start && /[\w$]/.test(text[w - 1])) w--;
						regex = REGEX_PRECEDING_KEYWORDS.has(text.slice(w, k + 1));
					} else if (!`]'"\``.includes(text[k])) return -1;
				}
				if (regex) {
					let inClass = false;
					let j = i + 1;
					for (; j < n && text[j] !== '\n'; j++) {
						const r = text[j];
						if (r === '\\') j++;
						else if (r === '[') inClass = true;
						else if (r === ']') inClass = false;
						else if (r === '/' && !inClass) break;
					}
					if (j >= n || text[j] !== '/') return -1;
					i = j + 1;
					continue;
				}
			}
			i++;
		}
		return -1;
	};
	let i = 0;
	while (i < n) {
		const c = text[i];
		if (c === "'" || c === '"') i = skipQuoted(i, c);
		else if (c === '/' && text[i + 1] === '/') i = skipLine(i);
		else if (c === '/' && text[i + 1] === '*') {
			const e = text.indexOf('*/', i + 2);
			if (e === -1) return null;
			i = e + 2;
		} else if (c === '`') {
			const end = skipTemplate(i);
			if (end === -1) return null;
			masked += text.slice(last, i) + `\0T${literals.length}\0`;
			literals.push(text.slice(i, end));
			ranges.push([i, end]);
			last = i = end;
		} else i++;
	}
	return { masked: masked + text.slice(last), literals, ranges };
}

/** `tidyForPrettier` の正規表現の後処理の本体（template literal の保護は呼び出し側）。 */
function tidyText(text, relPath) {
	let s = text
		.replace(/\n{3,}/g, '\n\n')
		// ブロックの先頭の空行・閉じ括弧/閉じタグの直前の空行
		.replace(/([{[(])\n\n+/g, '$1\n')
		.replace(/\n\n+(?=[ \t]*(?:[}\])]|<\/|\{\/|\{:))/g, '\n')
		// 最後の要素の後ろのカンマ（trailingComma: none）
		.replace(/,((?:\n[ \t]*\/\/[^\n]*)*\n[ \t]*[}\])])/g, '$1')
		.replace(/\n+$/, '\n');
	// 中身が空になったコンポーネント（`<Comp ...>\n</Comp>`）は prettier が 1 行 `<Comp ...></Comp>` にする。
	if (relPath.endsWith('.svelte'))
		s = s.replace(/(<([A-Z][\w.]*)(?=[\s>])[^<>\n]*(?<!\/)>)\n[ \t]*(<\/\2>)/g, '$1$3');
	// 1 行に収まるようになった「文字列だけの配列」と「文字列リテラルのユニオン」を 1 行へ戻す。
	// 幅は prettier と同じく、タブ = 2・全角（東アジアの広い文字）= 2 で数える。
	const fits = (line) =>
		line
			.replace(/\t/g, '  ')
			.replace(/[ᄀ-ᅟ⺀-〾ぁ-㏿㐀-䶿一-鿿ꀀ-꓏가-힣豈-﫿︰-﹏＀-｠￠-￦]/g, '  ').length <= 100;
	s = s.replace(
		/^([^\n]*\[)\n((?:[ \t]+'[^'\n]*',?\n)+)([ \t]*\][^\n]*)$/gm,
		(whole, head, items, tail) => {
			const list = items
				.trim()
				.split('\n')
				.map((l) => l.trim().replace(/,$/, ''))
				.join(', ');
			const line = `${head}${list}${tail.trim()}`;
			return fits(line) ? line : whole;
		}
	);
	s = s.replace(/^([^\n]*=)\n[ \t]+('[^'\n]*'(?: \| '[^'\n]*')*;)$/gm, (whole, head, union) => {
		const line = `${head} ${union}`;
		return fits(line) ? line : whole;
	});
	return s;
}

/**
 * 後処理の窓を、変わった範囲から前後に広げる行数。1 行化する配列（`[` 行・要素・`]` 行）や
 * 閉じ括弧の前の空行・末尾カンマは、変わった所に掛かる括弧のまとまりに収まる。そのまとまりが
 * 縫い目の上下に少し伸びる分（整形済みの配列・オブジェクトは数行〜十数行）を覆えば足りる。
 * 広げすぎると、縫い目と無関係な所（template literal の中の文字列など）まで変えてしまう。
 */
export const TIDY_WINDOW_MARGIN_LINES = 12;

/**
 * 編集前 `before` と結果 `after` の共通の接頭辞・接尾辞から、変わった範囲を含む
 * 「行の境目に揃えた窓」`[start, end)`（`after` 上の位置）を返す。離れた複数の置換は
 * その間をまとめて 1 範囲になる。変わっていなければ `null`。
 * @param {string} before
 * @param {string} after
 * @param {number} [margin]
 * @returns {{ start: number, end: number } | null}
 */
export function tidyWindow(before, after, margin = TIDY_WINDOW_MARGIN_LINES) {
	if (before === after) return null;
	const max = Math.min(before.length, after.length);
	let p = 0;
	while (p < max && before[p] === after[p]) p++;
	let q = 0;
	while (q < max - p && before[before.length - 1 - q] === after[after.length - 1 - q]) q++;
	// 行の境目へ。start は行頭へ、end は行末（改行の後ろ）へ。
	let start = after.lastIndexOf('\n', p - 1) + 1;
	let end = after.length - q;
	const eol = after.indexOf('\n', Math.max(end, start));
	end = eol === -1 ? after.length : eol + 1;
	for (let i = 0; i < margin && start > 0; i++) start = after.lastIndexOf('\n', start - 2) + 1;
	for (let i = 0; i < margin && end < after.length; i++) {
		const n = after.indexOf('\n', end);
		end = n === -1 ? after.length : n + 1;
	}
	return { start, end };
}

/**
 * `tidyForPrettier` を、編集で変わった所の近く（`tidyWindow`）だけに当てる。窓の外は
 * そのまま残す（template literal の中の文字列など、縫い目と無関係な所を変えない）。
 * ファイル末尾の改行の整えは、窓がファイル末尾に掛かるときだけ。
 * @param {string} relPath
 * @param {string} before
 * @param {string} after
 */
export function tidyEditedRegion(relPath, before, after) {
	const w = tidyWindow(before, after);
	if (!w) return after;
	// 窓の端が template literal の途中に掛かると、窓の中だけでは閉じが見えず保護できない。
	// 端が literal の中なら、その literal を丸ごと覆うよう窓を行単位で広げる。
	if (/\.(?:ts|js|mjs|svelte)$/.test(relPath)) {
		const found = extractTemplateLiterals(after);
		// 全文を読み取れないなら、窓の中だけでは literal の範囲がわからないので整えない（安全側）。
		if (!found) return after;
		{
			for (const [a, b] of found.ranges) {
				if (w.start > a && w.start < b) w.start = after.lastIndexOf('\n', a - 1) + 1;
				if (w.end > a && w.end < b) {
					const e = after.indexOf('\n', b);
					w.end = e === -1 ? after.length : e + 1;
				}
			}
		}
	}
	const head = after.slice(0, w.start);
	const tail = after.slice(w.end);
	const mid = after.slice(w.start, w.end);
	if (tail === '') return head + tidyForPrettier(relPath, mid);
	// 窓の後ろに続きがあるので、末尾の改行は整えず、窓の最後の改行だけ外して当てる。
	const nl = mid.endsWith('\n');
	return head + tidyForPrettier(relPath, nl ? mid.slice(0, -1) : mid) + (nl ? '\n' : '') + tail;
}

/**
 * 変換系エディット向けの純関数: `from` を `to` に置換するが、**冪等**。
 * - `from` があれば置換（1回目）。
 * - `from` が無く `to` があれば `null`（適用済み・2回目以降）。
 * - どちらも無ければ `undefined`（構造が変わった＝明示的失敗）。
 * `to` は削除後に必ず現れる「置換後の目印」を含む文字列であること。
 */
export function swap(s, from, to) {
	if (s.includes(from)) return s.split(from).join(to);
	if (s.includes(to)) return null;
	return undefined;
}

/**
 * JSON テキストを先頭から走査し、深さ 1 のキー `field` の値が文字列のとき、
 * その文字列リテラル（引用符込み）の `[開始, 終了)` を返す。無ければ undefined。
 * 文字列リテラル（エスケープ込み）と `{` `[` の深さを追う。
 */
export function findTopLevelStringValue(s, field) {
	let depth = 0;
	let i = 0;
	let key = null; // 深さ 1 で直前に読んだキー
	let valueOf = null; // `:` の直後で、値が属するキー
	while (i < s.length) {
		const c = s[i];
		if (c === '"') {
			let j = i + 1;
			while (j < s.length && s[j] !== '"') j += s[j] === '\\' ? 2 : 1;
			const end = j + 1;
			if (depth === 1) {
				if (valueOf !== null) {
					if (valueOf === field) return [i, end];
					valueOf = null;
				} else {
					key = JSON.parse(s.slice(i, end));
				}
			}
			i = end;
			continue;
		}
		if (c === '{' || c === '[') {
			depth++;
			valueOf = null;
		} else if (c === '}' || c === ']') {
			depth--;
			valueOf = null;
		} else if (c === ':' && depth === 1) {
			valueOf = key;
		} else if (c === ',' && depth === 1) {
			valueOf = null;
			key = null;
		}
		i++;
	}
	return undefined;
}

/**
 * 変更ログと失敗数を閉じ込めたエディタを生成する。
 *
 * `strict` は「pristine なコピー上での適用」専用モード: 削除系の
 * 「見つからない＝適用済み（null）」と removeFile/removeDir の「既に無い」を
 * **失敗に昇格**する。出荷ツリーには全アンカーが必ず在るはずなので、null は
 * アンカードリフト（対象ファイル側の変更に scaffold が追随していない）の
 * 兆候になる。再実行安全性が要る通常運用では strict を付けないこと
 * （template-acceptance の presets ジョブが唯一の想定利用者）。
 * `tidy` は編集結果を `tidyForPrettier()` で prettier の整形に寄せる（scaffold 用）。
 * @param {{ repoRoot: string, dryRun?: boolean, strict?: boolean, tidy?: boolean }} options
 */
export function createEditor({ repoRoot, dryRun = false, strict = false, tidy = false }) {
	/** 実行予定/実行済みの変更ログ（`--dry-run` 共用）。 */
	const changes = [];
	/**
	 * 編集（editFile / jsonField）の対象にしたリポジトリ相対パス（存在しなくても記録する）。
	 * verify-architecture の scaffold-acceptance-paths が、template-acceptance.yml の
	 * `paths` との一致を検査するため、scaffold 自身から「触るファイル」を得る記録。
	 * `addFile`（新規作成）は対象外 — 作るファイルはアンカーではない。
	 */
	const touched = new Set();
	/** 削除（removeFile / removeDir）の対象。消すだけなのでアンカーは無く、一致検査の対象外。 */
	const removed = new Set();
	let failures = 0;

	/**
	 * `relPath` を読み、`edit(before)` の戻り値で書き換える（契約は本ファイル
	 * 冒頭のとおり）。`--dry-run` では書き込まない。
	 *
	 * **対象ファイルが無い場合は「適用済み」扱い**（`removeFile`/`removeDir` と
	 * 同じ規約）。そのファイルを丸ごと消す remover が先に走った後の再実行では、
	 * 個別の行編集は既に用済みだからで、これが無いと「ディレクトリごと消す
	 * remover を含むプリセット（display）の2回目の実行」が常に赤くなる。
	 * パス綴りの誤りを見逃さないための担保は `--strict`: pristine コピーには
	 * 対象ファイルが必ず在るはずなので、そこでは失敗に昇格する（CI の
	 * template-acceptance は `--strict` で走る）。
	 */
	function editFile(relPath, label, edit) {
		touched.add(relPath);
		const abs = path.join(repoRoot, relPath);
		let before;
		try {
			before = fs.readFileSync(abs, 'utf8');
		} catch {
			if (strict) {
				console.error(`  ✗ ${relPath}: ${label} — strict: ファイルが見つかりません`);
				failures++;
				return;
			}
			changes.push(`  = ${relPath}: ${label}（対象ファイルなし・適用済み）`);
			return;
		}
		const result = edit(before);
		if (result === null) {
			if (strict) {
				// pristine コピーに「適用済み」は在り得ない = アンカードリフトの疑い。
				console.error(
					`  ✗ ${relPath}: ${label} — strict: 適用済み扱い（null）はアンカー不一致の疑い`
				);
				failures++;
				return;
			}
			// 既に目的の値（再実行）— スキップとして報告。
			changes.push(`  = ${relPath}: ${label}（変更なし・適用済み）`);
			return;
		}
		if (result === undefined) {
			console.error(
				`  ✗ ${relPath}: ${label} — 期待したパターンが見つかりません（構造が変わった可能性）`
			);
			failures++;
			return;
		}
		changes.push(`  ✔ ${relPath}: ${label}`);
		if (!dryRun) fs.writeFileSync(abs, tidy ? tidyEditedRegion(relPath, before, result) : result);
	}

	/**
	 * 現在の工程（scaffold の remover 1 つ）。`beginStep()` が工程の開始時に
	 * 「初回適用か」を 1 度だけ判定して固定する（工程の途中で印のファイルを
	 * 消しても、その工程の残りの削除は初回適用として扱う）。
	 * @type {{ marker: string | null, firstApply: boolean } | null}
	 */
	let step = null;

	/**
	 * 工程を始める。`markerRel` は**その工程が消すファイル/ディレクトリ**で、
	 * 「適用済みか」を判定する別の印になる。在れば初回適用、無ければ適用済み
	 * （再実行）とみなす。`editRemoval()` はこの判定で、削除系の「見つからない
	 * （null）」を失敗と適用済みに振り分ける。削除系の編集を持たない工程
	 * （足すだけの工程など）は `null` を渡す — その工程で `editRemoval()` を
	 * 呼ぶと投げる。
	 * @param {string | null} markerRel
	 */
	function beginStep(markerRel) {
		step = {
			marker: markerRel,
			firstApply: markerRel !== null && fs.existsSync(path.join(repoRoot, markerRel))
		};
	}

	/**
	 * 削除系エディット（`dropBlock` / `cut` / `cutToEnd` など、見つからないと
	 * `null` を返す純関数）用の `editFile`。
	 *
	 * 削除では「消したい塊が無い」が、再実行（適用済み）とアンカーのずれ
	 * （テンプレート側が変わって塊が別の書き方になった）のどちらでも起きる。
	 * `null` をそのまま `editFile` に渡すと後者も「適用済み」として黙って先へ
	 * 進み、消したファイルへの import が残るツリーでも `--dry-run` が緑になる
	 * （#325 PR2 で塞いだ穴）。そこで `beginStep()` の印で振り分ける:
	 *   - 初回適用（印がまだ在る）… `null` を `undefined` に読み替え、
	 *     `swap` のどちらも無いときと同じ「期待したパターンが見つかりません」の
	 *     明示的な失敗にする（`--strict` の有無に関係なく）。
	 *   - 再実行（印が既に無い）… `null` のまま＝適用済み（再実行安全）。
	 *     `--strict` では従来どおり失敗に昇格する。
	 * 工程が始まっていない、または印の無い工程では判定できないので、プログラムの
	 * 誤りとして投げる。
	 */
	function editRemoval(relPath, label, edit) {
		if (step === null || step.marker === null)
			throw new Error(
				`editRemoval(${relPath}): 削除系の編集は、印を渡した beginStep() の後でだけ呼べます`
			);
		const { firstApply } = step;
		editFile(relPath, label, (s) => {
			const result = edit(s);
			return result === null && firstApply ? undefined : result;
		});
	}

	/**
	 * JSON ファイルの、トップレベル（オブジェクトの深さ 1）の文字列フィールドを、
	 * 整形を保ったまま書き換える。入れ子の同名キーや `scripts` のキーなど、
	 * 他の場所には触れない（#1123・#1124）。
	 */
	function jsonField(relPath, field, to) {
		editFile(relPath, `${field} → "${to}"`, (s) => {
			const range = findTopLevelStringValue(s, field);
			if (range === undefined) return undefined;
			if (JSON.parse(s.slice(range[0], range[1])) === to) return null;
			return s.slice(0, range[0]) + JSON.stringify(to) + s.slice(range[1]);
		});
	}

	/**
	 * ファイルを冪等に削除する。既に無ければ静かにスキップ（適用済みとして
	 * 報告）。`--dry-run` では削除しない。
	 */
	function removeFile(relPath, label) {
		removed.add(relPath);
		const abs = path.join(repoRoot, relPath);
		if (!fs.existsSync(abs)) {
			if (strict) {
				console.error(`  ✗ ${relPath}: ${label} — strict: 削除対象が存在しません`);
				failures++;
				return;
			}
			changes.push(`  = ${relPath}: ${label}（削除済み）`);
			return;
		}
		changes.push(`  ✔ ${relPath}: ${label}（ファイル削除）`);
		if (!dryRun) fs.rmSync(abs, { force: true });
	}

	/**
	 * ディレクトリを冪等に再帰削除する。既に無ければ静かにスキップ。
	 * `--dry-run` では削除しない。
	 */
	function removeDir(relPath, label) {
		removed.add(relPath);
		const abs = path.join(repoRoot, relPath);
		if (!fs.existsSync(abs)) {
			if (strict) {
				console.error(`  ✗ ${relPath}: ${label} — strict: 削除対象が存在しません`);
				failures++;
				return;
			}
			changes.push(`  = ${relPath}: ${label}（削除済み）`);
			return;
		}
		changes.push(`  ✔ ${relPath}: ${label}（ディレクトリ削除）`);
		if (!dryRun) fs.rmSync(abs, { recursive: true, force: true });
	}

	/**
	 * ディレクトリを、**中身が空のときに限って**削除する（再帰はしない）。派生アプリが同じ
	 * フォルダに置いたほかのファイルを巻き込まないためで、`removeFile` で banto の物だけを
	 * 消した後に呼ぶ。ほかの物が残っていれば、消さずに報告だけする（失敗ではない）。
	 * 既に無ければ静かにスキップ（`--strict` でも失敗にしない。空かどうかは前提ではない）。
	 * `--dry-run` では消さないので、「この実行で消す予定の物」を除いて空かを見る。
	 */
	function removeDirIfEmpty(relPath, label) {
		const abs = path.join(repoRoot, relPath);
		if (!fs.existsSync(abs)) {
			changes.push(`  = ${relPath}: ${label}（削除済み）`);
			return;
		}
		const left = fs.readdirSync(abs).filter((name) => !removed.has(`${relPath}/${name}`));
		if (left.length > 0) {
			changes.push(`  = ${relPath}: ${label}（ほかのファイルがあるので残す: ${left.join(', ')}）`);
			return;
		}
		removed.add(relPath);
		changes.push(`  ✔ ${relPath}: ${label}（空のディレクトリ削除）`);
		if (!dryRun) fs.rmdirSync(abs);
	}

	/**
	 * ファイルを冪等に**作成**する（プリセットの「足す」工程用。
	 * display-preset-plan.md §3.2 / scaffold.mjs の `applyDisplayDefaults`）。
	 *
	 * 削除系の「見つからない＝適用済み」の鏡像として:
	 * - 既に**同じ内容**で在る … 適用済み（`--strict` では失敗＝2回目の適用を
	 *   pristine コピー検査に紛れ込ませない）。
	 * - 既に**違う内容**で在る … 明示的失敗（想定外の衝突を黙って上書きしない）。
	 * - 無い … 作成（`--dry-run` では書かない）。親ディレクトリは作る。
	 */
	function addFile(relPath, label, content) {
		const abs = path.join(repoRoot, relPath);
		if (fs.existsSync(abs)) {
			if (fs.readFileSync(abs, 'utf8') === content) {
				if (strict) {
					console.error(`  ✗ ${relPath}: ${label} — strict: 既に同内容で存在します（適用済み）`);
					failures++;
					return;
				}
				changes.push(`  = ${relPath}: ${label}（変更なし・適用済み）`);
				return;
			}
			console.error(`  ✗ ${relPath}: ${label} — 既存ファイルと内容が異なります（上書きしません）`);
			failures++;
			return;
		}
		changes.push(`  ✔ ${relPath}: ${label}（ファイル作成）`);
		if (!dryRun) {
			fs.mkdirSync(path.dirname(abs), { recursive: true });
			fs.writeFileSync(abs, content);
		}
	}

	/** 結果を標準出力へ。失敗があれば true を返す（呼び出し側で非0終了）。 */
	function report(header) {
		console.log(header);
		for (const line of changes) console.log(line);
		if (failures > 0) {
			console.error(
				`\n${failures} 件の編集が適用できませんでした。テンプレートの構造が変わった場合は本スクリプトも更新してください。`
			);
			return true;
		}
		return false;
	}

	return {
		changes,
		touched,
		removed,
		addFile,
		beginStep,
		editFile,
		editRemoval,
		jsonField,
		removeFile,
		removeDir,
		removeDirIfEmpty,
		report,
		get failures() {
			return failures;
		}
	};
}
