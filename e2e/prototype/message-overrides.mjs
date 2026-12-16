// PROTOTYPE (#1266 stage 1), not for main. Run in e2e/: node prototype/message-overrides.mjs <dir that holds b2-hook/ = a build with BANTO_I18N_MODE=hook>
import { chromium } from '@playwright/test';
import http from 'node:http';
import { readFileSync, existsSync, statSync, writeFileSync } from 'node:fs';
import { extname } from 'node:path';
const D = process.argv[2];
const ROOT = D + '/b2-hook';
const T = {
	'.js': 'text/javascript',
	'.css': 'text/css',
	'.html': 'text/html',
	'.svg': 'image/svg+xml',
	'.json': 'application/json',
	'.woff2': 'font/woff2',
	'.mjs': 'text/javascript'
};
http
	.createServer((q, r) => {
		let p = ROOT + decodeURIComponent(new URL(q.url, 'http://x').pathname);
		if (q.url.startsWith('/api')) {
			r.writeHead(404);
			return r.end();
		}
		if (!existsSync(p) || statSync(p).isDirectory()) p = ROOT + '/index.html';
		r.writeHead(200, { 'content-type': T[extname(p)] ?? 'application/octet-stream' });
		r.end(readFileSync(p));
	})
	.listen(4991);
const ja = JSON.parse(
	readFileSync('../apps/admin-template/messages/ja.json', 'utf8').replace(/^\uFEFF/, '')
);
delete ja.$schema;
const key = readFileSync('visual/theme.ts', 'utf8').match(/DEMO_AUTH_KEY\s*=\s*'([^']+)'/)?.[1];
console.log('authkey', key);
const b = await chromium.launch();
const out = [];
const open = async (set, locale = 'ja') => {
	const c = await b.newContext({ viewport: { width: 1440, height: 900 } });
	const p = await c.newPage();
	const errs = [];
	p.on('pageerror', (e) => errs.push(e.message));
	p.on('dialog', (d) => {
		errs.push('DIALOG');
		d.dismiss();
	});
	await p.addInitScript(
		([k, s, l]) => {
			sessionStorage.setItem(k, '1');
			localStorage.setItem('banto.locale', l);
			if (s) localStorage.setItem('banto.messageOverrides', JSON.stringify(s));
			window.__q = [];
			document.addEventListener('DOMContentLoaded', () => {
				window.__boot = !!document.getElementById('banto-boot-status');
			});
			window.__bantoProbe = (x) =>
				window.__q.push([x, !!document.getElementById('banto-boot-status')]);
		},
		[key, set, locale]
	);
	return { p, c, errs };
};
const go = async (p, u) => {
	await p.goto('http://localhost:4991' + u);
	await p.waitForFunction(() => !document.getElementById('banto-boot-status'));
	await p.waitForTimeout(900);
};
const ok = (n, v, d) => {
	out.push(!!v);
	console.log((v ? 'PASS ' : 'FAIL ') + n + (v ? '' : ' ' + JSON.stringify(d)));
};
{
	// a few renamed terms
	const { p, c, errs } = await open({
		locale: 'ja',
		texts: {
			ja: {
				'nav.items': '部品',
				'resource.rowCount': '全部で {count} 件 <b onclick=alert(1)>x</b> {nope}'
			}
		}
	});
	await go(p, '/items');
	const nav = await p.locator('nav').first().innerText();
	ok(
		'用語の変更が呼び出し側の変更なしで出る',
		nav.includes('部品') && !nav.includes('商品') && nav.includes('ダッシュボード'),
		nav
	);
	const t = await p.locator('body').innerText();
	ok(
		'差し込みが入り、HTML は文字のまま、知らない名前は残る',
		/全部で [\d,]+ 件 <b onclick=alert\(1\)>x<\/b> \{nope\}/.test(t) &&
			(await p.locator('b[onclick]').count()) === 0,
		t.slice(0, 400)
	);
	ok('エラーなし', !errs.length, errs);
	await p.screenshot({ path: D + '/term.png' });
	await c.close();
}
{
	const { p, c } = await open(null);
	await go(p, '/items');
	ok('上書きなしは標準の文言', (await p.locator('nav').first().innerText()).includes('商品'));
	await c.close();
}
{
	// an added language with a few texts, the rest from the fallback
	const { p, c, errs } = await open({
		locale: 'zh-Hans',
		fallback: 'ja',
		texts: {
			'zh-Hans': { 'nav.dashboard': '仪表板', 'nav.items': '产品', 'nav.settings': '设置' },
			ja: { 'nav.tree': '階層' }
		}
	});
	await go(p, '/items');
	const nav = await p.locator('nav').first().innerText();
	ok(
		'足した言語: 訳がある所は訳、無い所は補完用の言語（その上書きも含む）',
		nav.includes('仪表板') &&
			nav.includes('产品') &&
			nav.includes('階層') &&
			(await p.locator('body').innerText()).includes('件のデータを表示しています'),
		nav
	);
	ok('起動前の印があるうちに計測が始まる', await p.evaluate(() => window.__boot === true));
	ok(
		'Paraglide の言語と html lang は補完用のまま',
		(await p.evaluate(() => document.documentElement.lang)) === 'ja'
	);
	ok('足した言語: エラーなし', !errs.length, errs);
	await p.screenshot({ path: D + '/zh.png' });
	await c.close();
}
{
	// every key marked: what is left in Japanese bypasses the hook
	const all = Object.fromEntries(
		Object.entries(ja).map(([k, v]) => [
			k,
			'@' + [...v.matchAll(/\{\w+\}/g)].map((x) => x[0]).join('|') + '@'
		])
	);
	const left = {},
		early = new Set(),
		seen = new Set(),
		er = {};
	for (const u of [
		'/login',
		'/dashboard',
		'/items',
		'/items/new',
		'/items/1',
		'/items/report',
		'/tree',
		'/tree/workspace-dock',
		'/users',
		'/audit-log',
		'/settings/account',
		'/settings/appearance',
		'/settings/connectivity',
		'/settings/data',
		'/settings/security',
		'/ui-demo',
		'/ui-demo/wizard',
		'/chart-gallery',
		'/theme-lab',
		'/no-such-page'
	]) {
		const { p, c, errs } = await open({ locale: 'ja', texts: { ja: all } });
		await go(p, u);
		const r = await p.evaluate(() => {
			const J = /[ぁ-んァ-ヶ一-龠]/,
				o = new Set();
			const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
			while (w.nextNode()) {
				const n = w.currentNode;
				if (!['SCRIPT', 'STYLE'].includes(n.parentElement?.tagName) && J.test(n.data))
					o.add(n.data.trim().slice(0, 60));
			}
			for (const e of document.querySelectorAll(
				'[aria-label],[title],[placeholder],[aria-roledescription]'
			))
				for (const a of ['aria-label', 'title', 'placeholder', 'aria-roledescription'])
					if (J.test(e.getAttribute(a) ?? '')) o.add(a + ': ' + e.getAttribute(a).slice(0, 60));
			return { o: [...o], q: window.__q, url: location.pathname };
		});
		left[u + (r.url !== u ? ' -> ' + r.url : '')] = r.o;
		for (const [k, e] of r.q) {
			seen.add(k);
			if (e) early.add(k);
		}
		if (errs.length) er[u] = errs;
		await c.close();
	}
	writeFileSync(D + '/left.json', JSON.stringify(left, null, 1));
	console.log(
		'seen keys',
		seen.size,
		'early',
		[...early].length,
		JSON.stringify([...early].slice(0, 60))
	);
	console.log('errors', JSON.stringify(er).slice(0, 600));
	for (const [u, o] of Object.entries(left))
		console.log(u, o.length, JSON.stringify(o.slice(0, 7)).slice(0, 420));
}
for (const u of ['/audit-log', '/items/report', '/items', '/users', '/settings/appearance']) {
	const { p, c } = await open(null, 'en');
	await go(p, u);
	console.log(
		'en',
		u,
		JSON.stringify(
			await p.evaluate(() => {
				const J = /[ぁ-んァ-ヶ一-龠]/,
					o = [];
				for (const e of document.querySelectorAll('[aria-label],[title],[placeholder]'))
					for (const a of ['aria-label', 'title', 'placeholder'])
						if (J.test(e.getAttribute(a) ?? ''))
							o.push(
								a +
									': ' +
									e.getAttribute(a).slice(0, 50) +
									' <' +
									e.tagName +
									' ' +
									(e.getAttribute('role') ?? '') +
									'>'
							);
				return o;
			})
		)
	);
	await c.close();
}
console.log(out.filter(Boolean).length + '/' + out.length);
await b.close();
process.exit(0);
