// ADR-0043 の検証専用。既存サーバーへの接続指定は受け付けない。
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { existsSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { once } from 'node:events';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

if (!process.argv[2]) throw new Error('Specify the PostgreSQL bin directory');
const bin = resolve(process.argv[2]);
const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !/^PG/i.test(key)));
env.PGPASSWORD = randomBytes(32).toString('hex');
env.PGCONNECT_TIMEOUT = '5';
const listener = createServer();
listener.listen(0, '127.0.0.1');
await once(listener, 'listening');
const port = String(listener.address().port);
listener.close();
await once(listener, 'close');

const prefix = join(realpathSync('.'), '.pg-cutover-');
const root = mkdtempSync(prefix);
const data = join(root, 'data');
const pw = join(root, 'pw');
const client = [
	'-X',
	'-w',
	'-qAt',
	'-v',
	'ON_ERROR_STOP=1',
	'-h',
	'127.0.0.1',
	'-p',
	port,
	'-U',
	'lab',
	'-d',
	'postgres'
];
function run(tool, args, input, discard = false) {
	const result = spawnSync(join(bin, tool), args, {
		env,
		input,
		encoding: 'utf8',
		windowsHide: true,
		timeout: 60000,
		// Windows で postgres が pg_ctl のパイプを継承すると起動待ちが終わらない。
		stdio: tool === 'pg_ctl' ? 'ignore' : ['pipe', discard ? 'ignore' : 'pipe', 'pipe']
	});
	if (result.error) throw result.error;
	assert.equal(result.status, 0, result.stderr);
	return result.stdout?.trim().replaceAll('\r\n', '\n');
}
const sql = (input) => run('psql', client, input);
const ctl = (...args) => run('pg_ctl', ['-D', data, '-w', ...args]);

// 試験は selected → opening の一段階に限定。表と関数の所有者はログイン不能。
const setup = `
BEGIN;
CREATE ROLE keeper;
CREATE ROLE writer;
CREATE ROLE reader;
CREATE SCHEMA lab AUTHORIZATION keeper;
SET ROLE keeper;
CREATE TABLE lab.records (
 site int, generation bigint, operation int NOT NULL, phase text NOT NULL,
 digest bytea NOT NULL CHECK(octet_length(digest)=32),
 PRIMARY KEY(site, generation)
);
INSERT INTO lab.records
 SELECT site, 1, 10, 'selected', sha256('selected') FROM generate_series(1,4) AS site;
CREATE FUNCTION lab.opening(target int, expected bigint, op int, next_digest bytea)
 RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
 INSERT INTO lab.records
 SELECT site, generation + 1, operation, 'opening', next_digest
 FROM lab.records
 WHERE site = target AND generation = expected AND operation = op AND phase = 'selected'
 AND generation = (SELECT max(generation) FROM lab.records WHERE site = target)
 ON CONFLICT (site, generation) DO NOTHING;
 RETURN FOUND;
END $$;
REVOKE ALL ON FUNCTION lab.opening(int,bigint,int,bytea) FROM PUBLIC;
GRANT USAGE ON SCHEMA lab TO writer, reader;
GRANT SELECT ON lab.records TO reader;
GRANT EXECUTE ON FUNCTION lab.opening(int,bigint,int,bytea) TO writer;
COMMIT;
`;
const append = (site, digest = 'first', generation = 1, operation = 10) =>
	`SELECT lab.opening(${site},${generation},${operation},sha256('${digest}'));`;
const write = (statement) => sql('SET ROLE writer; ' + statement);
function verify(site, digest) {
	const rows = sql(`SET ROLE reader; SELECT generation, operation, phase, digest=sha256('${digest}')
 FROM lab.records WHERE site=${site} ORDER BY generation;`);
	assert.equal(rows, digest === 'selected' ? '1|10|selected|t' : '1|10|selected|f\n2|10|opening|t');
}

function permissions() {
	for (const [role, command] of [
		['writer', "INSERT INTO lab.records VALUES(1,2,10,'opening',sha256('x'));"],
		['writer', "UPDATE lab.records SET phase='opening';"],
		['writer', 'DELETE FROM lab.records;'],
		['writer', 'TRUNCATE lab.records;'],
		['reader', append(1)]
	]) {
		const result = spawnSync(join(bin, 'psql'), [...client, '-v', 'VERBOSITY=verbose'], {
			env,
			encoding: 'utf8',
			windowsHide: true,
			timeout: 10000,
			input: 'SET ROLE ' + role + '; ' + command
		});
		assert.equal(result.status, 3, result.stderr);
		assert.match(result.stderr, /42501/);
	}
	assert.equal(write(append(1, 'first', 1, 11) + append(1, 'first', 2) + append(99)), 'f\nf\nf');
	verify(1, 'selected');
	console.log('PASS permissions, wrong operation, generation and unknown site');
}

// 先行接続が未確定の間に後続が実際に待機したことを正本で確認する。
async function race(site, commit) {
	const sessions = [];
	let failure;
	const session = (name) => {
		const child = spawn(join(bin, 'psql'), client, {
			env: { ...env, PGAPPNAME: name },
			windowsHide: true,
			timeout: 30000
		});
		let output = '',
			error = '';
		child.stdout.on('data', (chunk) => {
			output += chunk;
		});
		child.stderr.on('data', (chunk) => {
			error += chunk;
		});
		// 待機中の EPIPE も試験の失敗として回収する。起動失敗時も close まで待つ。
		const fail = (cause) => {
			failure ??= new Error(`psql ${name}: ${cause.message}`, { cause });
			if (child.stdin.destroyed === false) child.stdin.destroy();
		};
		child.on('error', fail);
		child.stdin.on('error', fail);
		const closed = new Promise((resolve) => child.once('close', resolve));
		const connection = {
			child,
			closed,
			send(statement, end = false) {
				const done = (err) => {
					if (err) fail(err);
				};
				if (end) child.stdin.end(statement, done);
				else child.stdin.write(statement, done);
			},
			check(expected) {
				if (failure) throw failure;
				assert.equal(child.exitCode, 0, error);
				assert.equal(output.trim(), expected);
			}
		};
		sessions.push(connection);
		return connection;
	};
	async function waitFor(condition) {
		const deadline = Date.now() + 10000;
		for (;;) {
			if (failure) throw failure;
			for (const { child } of sessions) {
				if (child.exitCode !== null || child.signalCode !== null)
					throw new Error('psql exited before the expected lock state: ' + condition);
			}
			if (sql('SELECT EXISTS(SELECT FROM pg_stat_activity WHERE ' + condition + ');') === 't')
				return;
			if (Date.now() > deadline) throw new Error('No matching session: ' + condition);
			await delay(50);
		}
	}
	try {
		const first = session('leader');
		const second = session('follower');
		first.send('SET ROLE writer; BEGIN; ' + append(site) + '\n');
		await waitFor(
			"application_name='leader' AND state='idle in transaction' AND query LIKE 'SELECT lab.opening%'"
		);
		second.send('SET ROLE writer; ' + append(site, 'second') + '\n', true);
		await waitFor(
			"application_name='follower' AND (SELECT pid FROM pg_stat_activity WHERE application_name='leader')=ANY(pg_blocking_pids(pid))"
		);
		// EOF の場合は COMMIT せずに切断。未確定の追記は PostgreSQL が破棄する。
		first.send(commit ? 'COMMIT;\n' : '', true);
		await Promise.all([first.closed, second.closed]);
		first.check('t');
		second.check(commit ? 'f' : 't');
		verify(site, commit ? 'first' : 'second');
		console.log('PASS concurrent append, leader ' + (commit ? 'committed' : 'disconnected'));
	} finally {
		for (const { child } of sessions)
			if (child.exitCode === null && child.signalCode === null) child.kill();
		await Promise.all(sessions.map(({ closed }) => closed));
	}
}

function lostResult() {
	// 管理側が結果を失う状況を模擬。psql の標準出力は破棄し、別接続でのみ確定値を調べる。
	run('psql', client, 'SET ROLE writer; BEGIN; ' + append(3) + ' COMMIT;', true);
	verify(3, 'first');
	assert.equal(write(append(3) + append(3, 'second') + append(3, 'second', 2)), 'f\nf\nf');
	verify(3, 'first');
	verify(4, 'selected');
	console.log('PASS discarded result, retry and independent site');
}

try {
	writeFileSync(pw, env.PGPASSWORD + '\n', { mode: 0o600 });
	run('initdb', [
		'-D',
		data,
		'-U',
		'lab',
		'--pwfile=' + pw,
		'-A',
		'scram-sha-256',
		'--no-locale',
		'-E',
		'UTF8'
	]);
	rmSync(pw);
	ctl('-l', join(root, 'server.log'), '-o', '-h 127.0.0.1 -p ' + port, 'start');
	assert.equal(
		sql(
			"SELECT current_setting('fsync'),current_setting('synchronous_commit'),pg_is_in_recovery();"
		),
		'on|on|f'
	);
	sql(setup);
	permissions();
	await race(1, true);
	await race(2, false);
	lostResult();
} finally {
	if (existsSync(join(data, 'postmaster.pid'))) ctl('-m', 'fast', 'stop');
	if (
		!existsSync(join(data, 'postmaster.pid')) &&
		root.startsWith(prefix) &&
		realpathSync(root) === root
	)
		rmSync(root, { recursive: true, force: true });
}
