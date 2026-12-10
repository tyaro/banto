#!/usr/bin/env node
/**
 * `/ui-demo` の PdfViewer のカードが開く見本の PDF を作る（#1189 PR2、ADR-0041）。
 *
 *   node scripts/make-ui-demo-pdfs.mjs          … 書き出す
 *   node scripts/make-ui-demo-pdfs.mjs --check  … 今のファイルが生成結果と同じかだけ確かめる
 *
 * 出力（コミットする。ビルドでは作らない）:
 *   - apps/admin-template/static/ui-demo/pdf/sample.pdf
 *       2 ページ。標準 14 フォントを**埋め込まずに**使う。Helvetica は端末のフォントで描かれ
 *       （pdf.js の既定）、ZapfDingbats の記号は `standardFontDataUrl` のファイルで描かれる。
 *   - apps/admin-template/static/ui-demo/pdf/cjk-no-embed.pdf
 *       1 ページ、日本語の文字だけ。Type0 フォント（Adobe-Japan1、`UniJIS-UTF16-H`）を
 *       **埋め込まずに**使う → 文字コードを読むのに CMap（`cMapUrl`）が要る。字形は端末のフォント。
 *
 * どちらも手書きの PDF で、他人の著作物・フォントのデータは入っていない。中身は ASCII だけ
 * （日本語は 16 進の文字列）。xref の位置がずれるので、改行は LF のまま（.gitattributes で binary）。
 * 依存は足さない（Node 標準のみ）。
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT_DIR = path.join(ROOT, 'apps/admin-template/static/ui-demo/pdf');

/** `objects[i]` が番号 i+1 のオブジェクトの中身。1 番が Catalog。 */
function buildPdf(objects) {
	let out = '%PDF-1.4\n';
	const offsets = [];
	objects.forEach((body, i) => {
		offsets.push(out.length);
		out += `${i + 1} 0 obj\n${body}\nendobj\n`;
	});
	const xref = out.length;
	out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
	for (const offset of offsets) out += `${String(offset).padStart(10, '0')} 00000 n \n`;
	out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
	// 中身は ASCII だけなので、文字数 = バイト数（xref の位置が合う）。
	if (/[^\n -~]/.test(out)) throw new Error('PDF の中身に ASCII 以外が混ざった');
	return out;
}

const stream = (content) => `<< /Length ${content.length} >>\nstream\n${content}\nendstream`;

/** UTF-16BE の 16 進の文字列（`UniJIS-UTF16-H` の文字コード）。 */
const utf16Hex = (text) =>
	[...text]
		.flatMap((ch) => {
			const units = [];
			for (let i = 0; i < ch.length; i++) units.push(ch.charCodeAt(i));
			return units;
		})
		.map((unit) => unit.toString(16).padStart(4, '0').toUpperCase())
		.join('');

function samplePdf() {
	const page1 = [
		// 帯と枠（文字が無くても何か描かれる）
		'0.13 0.32 0.60 rg 0 742 595 100 re f',
		'0.92 0.94 0.97 rg 56 420 483 260 re f',
		'0.13 0.32 0.60 RG 2 w 56 420 483 260 re S',
		'BT 1 1 1 rg /F2 28 Tf 56 782 Td (PDF viewer sample) Tj ET',
		'BT 0 0 0 rg /F1 16 Tf 56 700 Td (Page 1 of 2) Tj ET',
		'BT /F1 13 Tf 72 640 Td 20 TL (This file is drawn on a canvas by pdf.js.) Tj T* (No font is embedded: Helvetica comes from the device,) Tj T* (and the four marks below, ZapfDingbats, from standard_fonts/.) Tj T* (Use the buttons above to turn the page and to zoom.) Tj ET',
		// ZapfDingbats: チェック・星・丸・四角
		'BT 0.13 0.32 0.60 rg /F3 30 Tf 72 530 Td (4  H  l  n) Tj ET',
		'0.85 0.33 0.10 rg 72 450 120 60 re f',
		'0.20 0.55 0.30 rg 212 450 120 60 re f',
		'0.55 0.30 0.65 rg 352 450 120 60 re f'
	].join('\n');
	const page2 = [
		'0.20 0.55 0.30 rg 0 742 595 100 re f',
		'BT 1 1 1 rg /F2 28 Tf 56 782 Td (Second page) Tj ET',
		'BT 0 0 0 rg /F1 16 Tf 56 700 Td (Page 2 of 2) Tj ET',
		'0.13 0.32 0.60 RG 3 w 56 300 483 340 re S',
		'0.13 0.32 0.60 RG 1 w 56 300 m 539 640 l S 56 640 m 539 300 l S'
	].join('\n');
	const resources = '/Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R >> >>';
	return buildPdf([
		'<< /Type /Catalog /Pages 2 0 R >>',
		'<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>',
		`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] ${resources} /Contents 8 0 R >>`,
		`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] ${resources} /Contents 9 0 R >>`,
		'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>',
		'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>',
		'<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>',
		stream(page1),
		stream(page2)
	]);
}

function cjkPdf() {
	// 文字だけ（図形を描かない）。CMap が無いと文字コードを読めず、ページは白いままになる。
	const content = [
		`BT 0 0 0 rg /F1 40 Tf 30 150 Td <${utf16Hex('日本語の文字')}> Tj ET`,
		`BT 0 0 0 rg /F1 24 Tf 30 90 Td <${utf16Hex('フォントを埋め込まない')}> Tj ET`,
		`BT 0 0 0 rg /F1 24 Tf 30 45 Td <${utf16Hex('漢字・かな・カナ')}> Tj ET`
	].join('\n');
	return buildPdf([
		'<< /Type /Catalog /Pages 2 0 R >>',
		'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
		'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 220] /Resources << /Font << /F1 4 0 R >> >> /Contents 7 0 R >>',
		'<< /Type /Font /Subtype /Type0 /BaseFont /Banto-NoEmbed-Gothic /Encoding /UniJIS-UTF16-H /DescendantFonts [5 0 R] >>',
		'<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Banto-NoEmbed-Gothic /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /FontDescriptor 6 0 R /DW 1000 >>',
		'<< /Type /FontDescriptor /FontName /Banto-NoEmbed-Gothic /Flags 4 /FontBBox [0 -120 1000 880] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 740 /StemV 90 >>',
		stream(content)
	]);
}

const files = { 'sample.pdf': samplePdf(), 'cjk-no-embed.pdf': cjkPdf() };

if (process.argv.includes('--check')) {
	let stale = false;
	for (const [name, body] of Object.entries(files)) {
		const file = path.join(OUT_DIR, name);
		const current = fs.existsSync(file) ? fs.readFileSync(file, 'latin1') : null;
		if (current !== body) {
			stale = true;
			console.error(
				`✗ ${path.relative(ROOT, file)} が生成結果と違う（node scripts/make-ui-demo-pdfs.mjs で作り直す）`
			);
		}
	}
	process.exit(stale ? 1 : 0);
}

fs.mkdirSync(OUT_DIR, { recursive: true });
for (const [name, body] of Object.entries(files)) {
	fs.writeFileSync(path.join(OUT_DIR, name), body, 'latin1');
	console.log(`✓ ${name}（${body.length} バイト）`);
}
