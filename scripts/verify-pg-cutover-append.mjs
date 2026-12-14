// ADR-0043 の検証専用。既存サーバーへの接続指定は受け付けない。
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import {
	cpSync,
	existsSync,
	mkdtempSync,
	readFileSync,
	realpathSync,
	renameSync,
	rmSync,
	unlinkSync,
	writeFileSync
} from 'node:fs';
import { createServer as createHttpServer } from 'node:http';
import { createConnection, createServer } from 'node:net';
import { once } from 'node:events';
import { join, resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

if (!process.argv[2]) throw new Error('Specify the PostgreSQL bin directory');
const bin = resolve(process.argv[2]);
const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !/^PG/i.test(key)));
env.PGPASSWORD = randomBytes(32).toString('hex');
env.PGCONNECT_TIMEOUT = '5';
const recordAdminEnv = { ...env, PGPASSWORD: randomBytes(32).toString('hex') };
async function reservePorts() {
	// 一方を解放してからもう一方を選ぶと同じポートを得ることがある。
	const listeners = [createServer(), createServer()];
	try {
		return await Promise.all(
			listeners.map(async (listener) => {
				listener.listen(0, '127.0.0.1');
				await once(listener, 'listening');
				return String(listener.address().port);
			})
		);
	} finally {
		await Promise.all(
			listeners.map((listener) => new Promise((resolve) => listener.close(resolve)))
		);
	}
}
const [port, recordPort] = await reservePorts();

const prefix = join(realpathSync('.'), '.pg-cutover-');
const root = mkdtempSync(prefix);
const data = join(root, 'data');
const snapshot = join(root, 'snapshot');
const other = join(root, 'other');
const external = join(root, 'external');
const externalSnapshot = join(root, 'external-snapshot');
const pw = join(root, 'pw');
const sites = [1, 2, 3, 4, 5, 6, 7, 8];
const passwords = new Map();
const client = (site, endpoint = port, user = site === undefined ? 'lab' : 'writer_' + site) => [
	'-X',
	'-w',
	'-qAt',
	'-v',
	'ON_ERROR_STOP=1',
	'-h',
	'127.0.0.1',
	'-p',
	endpoint,
	'-U',
	user,
	'-d',
	'postgres'
];
function writerEnv(site) {
	assert(passwords.has(site));
	return { ...env, PGPASSWORD: passwords.get(site) };
}
function run(tool, args, input, discard = false, environment = env) {
	const result = spawnSync(join(bin, tool), args, {
		env: environment,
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
const sql = (input, endpoint) =>
	run(
		'psql',
		client(undefined, endpoint),
		input,
		false,
		endpoint === recordPort ? recordAdminEnv : env
	);
const ctl = (directory, ...args) => run('pg_ctl', ['-D', directory, '-w', ...args]);

// 試験は selected → opening の一段階に限定。表と関数の所有者はログイン不能。
const setup = `
BEGIN;
CREATE ROLE keeper;
CREATE ROLE writer;
CREATE ROLE reader;
${sites.map((site) => `CREATE ROLE writer_${site} LOGIN IN ROLE writer;`).join('\n')}
CREATE SCHEMA lab AUTHORIZATION keeper;
SET ROLE keeper;
CREATE TABLE lab.sites (site int PRIMARY KEY, login_oid oid UNIQUE NOT NULL);
${sites.map((site) => `INSERT INTO lab.sites VALUES (${site}, 'writer_${site}'::regrole);`).join('\n')}
CREATE TABLE lab.records (
 site int, generation bigint, operation int NOT NULL, phase text NOT NULL,
 digest bytea NOT NULL CHECK(octet_length(digest)=32),
 PRIMARY KEY(site, generation)
);
INSERT INTO lab.records
 SELECT site, 1, 10, 'selected', sha256('selected') FROM lab.sites;
CREATE FUNCTION lab.opening(target int, expected bigint, op int, next_digest bytea)
 RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
 INSERT INTO lab.records
 SELECT site, generation + 1, operation, 'opening', next_digest
 FROM lab.records
 WHERE site = target AND generation = expected AND operation = op AND phase = 'selected'
 AND EXISTS (SELECT FROM lab.sites WHERE site = target AND login_oid = session_user::regrole)
 AND generation = (SELECT max(generation) FROM lab.records WHERE site = target)
 ON CONFLICT (site, generation) DO NOTHING;
 RETURN FOUND;
END $$;
REVOKE ALL ON FUNCTION lab.opening(int,bigint,int,bytea) FROM PUBLIC;
CREATE VIEW lab.own_records WITH (security_barrier=true) AS
 SELECT r.* FROM lab.records r JOIN lab.sites s USING (site)
 WHERE s.login_oid = session_user::regrole;
GRANT USAGE ON SCHEMA lab TO writer, reader;
GRANT SELECT ON lab.records TO reader;
GRANT SELECT ON lab.own_records TO writer;
GRANT EXECUTE ON FUNCTION lab.opening(int,bigint,int,bytea) TO writer;
COMMIT;
`;
const append = (site, digest = 'first', generation = 1, operation = 10) =>
	`SELECT lab.opening(${site},${generation},${operation},sha256('${digest}'));`;
const asWriter = (site, statement) => run('psql', client(site), statement, false, writerEnv(site));
function verify(site, digest) {
	const rows =
		sql(`SET ROLE reader; SELECT site, generation, operation, phase, digest=sha256('${digest}')
 FROM lab.records WHERE site=${site} ORDER BY generation;`);
	assert.equal(
		rows,
		digest === 'selected'
			? `${site}|1|10|selected|t`
			: `${site}|1|10|selected|f\n${site}|2|10|opening|t`
	);
	// WHERE 句を付けず、別の導入先の行が一件でも見えたら失敗させる。
	assert.equal(
		asWriter(
			site,
			`SELECT site, generation, operation, phase, digest=sha256('${digest}')
 FROM lab.own_records ORDER BY generation;`
		),
		rows
	);
}

function permissions() {
	for (const [role, command] of [
		['writer', "INSERT INTO lab.records VALUES(1,2,10,'opening',sha256('x'));"],
		['writer', "UPDATE lab.records SET phase='opening';"],
		['writer', 'DELETE FROM lab.records;'],
		['writer', 'TRUNCATE lab.records;'],
		['writer', 'SELECT * FROM lab.records;'],
		['writer', 'SET ROLE reader;'],
		['writer', 'UPDATE lab.sites SET site=99;'],
		['writer', 'SET ROLE writer_2;'],
		['reader', append(1)]
	]) {
		const writer = role === 'writer';
		const result = spawnSync(
			join(bin, 'psql'),
			[...client(writer ? 1 : undefined), '-v', 'VERBOSITY=verbose'],
			{
				env: writer ? writerEnv(1) : env,
				encoding: 'utf8',
				windowsHide: true,
				timeout: 10000,
				input: writer ? command : 'SET ROLE reader; ' + command
			}
		);
		assert.equal(result.status, 3, result.stderr);
		assert.match(result.stderr, /42501/);
	}
	assert.equal(
		asWriter(1, append(1, 'first', 1, 11) + append(1, 'first', 2) + append(99)),
		'f\nf\nf'
	);
	assert.equal(asWriter(1, append(2) + 'SET ROLE writer; ' + append(2)), 'f\nf');
	assert.equal(asWriter(2, append(1)), 'f');
	verify(2, 'selected');
	verify(1, 'selected');
	console.log('PASS login binding, permissions, wrong operation, generation and unknown site');
}

async function withSessions(site, exercise) {
	const sessions = [];
	let failure;
	const session = (name, login = site) => {
		const child = spawn(join(bin, 'psql'), client(login), {
			env: { ...writerEnv(login), PGAPPNAME: name },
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
			check(expected, status = 0) {
				if (failure) throw failure;
				assert.equal(child.exitCode, status, error);
				assert.equal(output.trim().replaceAll('\r\n', '\n'), expected, name);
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
					throw new Error('psql exited before the expected session state: ' + condition);
			}
			if (sql('SELECT EXISTS(SELECT FROM pg_stat_activity WHERE ' + condition + ');') === 't')
				return;
			if (Date.now() > deadline) throw new Error('No matching session: ' + condition);
			await delay(50);
		}
	}
	try {
		await exercise(session, waitFor);
	} finally {
		for (const { child } of sessions)
			if (child.exitCode === null && child.signalCode === null) child.kill();
		await Promise.all(sessions.map(({ closed }) => closed));
	}
}

// 先行接続が未確定の間に後続が実際に待機したことを正本で確認する。
async function race(site, commit) {
	await withSessions(site, async (session, waitFor) => {
		const first = session('leader');
		const second = session('follower');
		first.send('BEGIN; ' + append(site) + '\n');
		await waitFor(
			"application_name='leader' AND state='idle in transaction' AND query LIKE 'SELECT lab.opening%'"
		);
		second.send(append(site, 'second') + '\n', true);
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
	});
}

function lostResult() {
	// 管理側が結果を失う状況を模擬。psql の標準出力は破棄し、別接続でのみ確定値を調べる。
	run('psql', client(3), 'BEGIN; ' + append(3) + ' COMMIT;', true, writerEnv(3));
	verify(3, 'first');
	assert.equal(asWriter(3, append(3) + append(3, 'second') + append(3, 'second', 2)), 'f\nf\nf');
	verify(3, 'first');
	verify(4, 'selected');
	console.log('PASS discarded result, retry and independent site');
}

// COMMIT 直前に試験用の一接続だけ応答転送を停止する。通信内容は解析・記録しない。
async function lostCommitReply() {
	const site = 5;
	let front, back, child, closed, failure;
	let dropped = false;
	const relay = createServer((socket) => {
		if (front) return socket.destroy();
		front = socket;
		back = createConnection({ host: '127.0.0.1', port: Number(port) });
		const fail = (err) => {
			failure ??= err;
			front.destroy();
			back.destroy();
		};
		front.on('error', fail);
		back.on('error', fail);
		front.pipe(back).pipe(front);
	});
	relay.listen(0, '127.0.0.1');
	await once(relay, 'listening');
	try {
		child = spawn(join(bin, 'psql'), client(site, String(relay.address().port)), {
			env: writerEnv(site),
			windowsHide: true,
			timeout: 15000
		});
		closed = new Promise((resolve) => child.once('close', resolve));
		const fail = (err) => {
			failure ??= err;
		};
		child.on('error', fail);
		child.stdin.on('error', fail);
		child.stderr.resume();
		let result = '';
		child.stdout.on('data', (chunk) => {
			result += chunk;
			if (result.trim() !== 't' || !result.endsWith('\n') || !back || dropped) return;
			// 追記成功の行を psql が出力してから、COMMIT の応答だけを遮断する。
			back.unpipe(front);
			back.once('data', () => {
				dropped = true;
				front.destroy();
				back.destroy();
			});
			back.resume();
			child.stdin.end('COMMIT;\n');
		});
		child.stdin.write('BEGIN; ' + append(site) + '\n');
		await closed;
		if (failure) throw failure;
		assert.equal(result.trim(), 't');
		assert(dropped, 'No reply was dropped');
		assert.equal(child.exitCode, 2, 'psql must report a lost connection');
		verify(site, 'first');
		assert.equal(asWriter(site, append(site, 'second')), 'f');
		verify(site, 'first');
		console.log('PASS lost COMMIT reply, fresh read and retry');
	} finally {
		if (child && child.exitCode === null && child.signalCode === null) child.kill();
		front?.destroy();
		back?.destroy();
		relay.close();
		await closed;
	}
}

function setPassword(site) {
	const password = randomBytes(32).toString('hex');
	// 使い捨ての秘密は標準入力だけで設定し、設定失敗時の SQL も表示しない。
	const result = spawnSync(join(bin, 'psql'), client(), {
		env,
		windowsHide: true,
		timeout: 10000,
		stdio: ['pipe', 'ignore', 'ignore'],
		input: `ALTER ROLE writer_${site} PASSWORD '${password}';`
	});
	assert.equal(result.status, 0, 'Failed to initialize test login');
	passwords.set(site, password);
}

function expectLoginDenied(site, previous, reason) {
	const stale = spawnSync(join(bin, 'psql'), client(site), {
		env: previous,
		windowsHide: true,
		timeout: 10000,
		input: 'SELECT 1;',
		encoding: 'utf8',
		stdio: ['pipe', 'ignore', 'pipe']
	});
	assert.equal(stale.status, 2, 'Unexpected connection result');
	assert.match(stale.stderr, reason);
}

function loginLifecycle() {
	const site = 4;
	const identity = 'SELECT session_user::regrole::oid;';
	const original = asWriter(site, identity);
	const previous = writerEnv(site);
	setPassword(site);
	expectLoginDenied(site, previous, /password authentication failed/);
	assert.equal(asWriter(site, identity), original);
	verify(site, 'selected');

	// 同名で作り直したログインは共通権限を持っていても、旧登録を継承しない。
	sql('DROP ROLE writer_4; CREATE ROLE writer_4 LOGIN IN ROLE writer;');
	setPassword(site);
	assert.notEqual(asWriter(site, identity), original);
	assert.equal(asWriter(site, 'SELECT count(*) FROM lab.own_records;'), '0');
	assert.equal(asWriter(site, append(site)), 'f');
	assert.match(original, /^\d+$/);
	const rebind = `UPDATE lab.sites SET login_oid='writer_4'::regrole
 WHERE site=4 AND login_oid=${original}::oid RETURNING site;`;
	assert.equal(sql(rebind), '4');
	assert.equal(sql(rebind), '');
	verify(site, 'selected');
	// 導入先 5 はまだ selected。遷移済みという理由で拒否されるケースを除外する。
	assert.equal(asWriter(site, append(5) + append(site)), 'f\nt');
	verify(5, 'selected');
	verify(site, 'first');
	console.log('PASS password rotation, same-name recreation and explicit re-registration');
}

// 失効だけでは古いスナップショットを破棄できないことを示す試験。実運用の順序は設計 §6。
async function revokeSessions() {
	await withSessions(6, async (session, waitFor) => {
		const normal = session('normal');
		const frozen = session('frozen');
		const control = session('control', 5);
		const read = 'SELECT count(*) FROM lab.own_records;\n';
		normal.send(read);
		frozen.send('BEGIN ISOLATION LEVEL REPEATABLE READ; ' + read);
		control.send(read);
		await waitFor(`(SELECT count(*) FROM pg_stat_activity
			WHERE application_name IN ('normal','frozen','control')
			AND state IN ('idle','idle in transaction') AND query LIKE 'SELECT count(*) FROM lab.own_records%')=3`);

		setPassword(6);
		sql('ALTER ROLE writer_6 NOLOGIN;');
		expectLoginDenied(6, writerEnv(6), /not permitted to log in/);
		normal.send('SELECT site FROM lab.own_records;\n');
		await waitFor(
			"application_name='normal' AND state='idle' AND query LIKE 'SELECT site FROM lab.own_records%'"
		);
		assert.equal(
			sql("DELETE FROM lab.sites WHERE site=6 AND login_oid='writer_6'::regrole RETURNING site;"),
			'6'
		);
		// 通常接続は失効を認識する。古いトランザクションはまだ追記できるので確定させない。
		for (const connection of [normal, frozen]) connection.send(read + append(6) + '\n');
		await waitFor(`(SELECT count(*) FROM pg_stat_activity WHERE application_name IN ('normal','frozen')
			AND state IN ('idle','idle in transaction') AND query LIKE 'SELECT lab.opening%')=2`);
		const target =
			"datname=current_database() AND usesysid='writer_6'::regrole AND backend_type='client backend'";
		assert.equal(
			sql(`SELECT pg_terminate_backend(pid,5000) FROM pg_stat_activity
			WHERE ${target} AND application_name IN ('normal','frozen');`),
			't\nt'
		);
		assert.equal(sql(`SELECT count(*) FROM pg_stat_activity WHERE ${target};`), '0');
		for (const connection of [normal, frozen]) connection.send('SELECT 1;\n', true);
		control.send(read, true);
		await Promise.all([normal.closed, frozen.closed, control.closed]);
		normal.check('1\n6\n0\nf', 2);
		frozen.check('1\n1\nt', 2);
		control.check('1\n1');
	});
	assert.equal(sql('SELECT generation,phase FROM lab.records WHERE site=6;'), '1|selected');
	// ログインだけを再許可しても登録が復活しないことを確認する。
	sql('ALTER ROLE writer_6 LOGIN;');
	assert.equal(asWriter(6, 'SELECT count(*) FROM lab.own_records;' + append(6)), '0\nf');
	sql('ALTER ROLE writer_6 NOLOGIN;');
	console.log('PASS login suspension, snapshot isolation, scoped disconnect and rollback');
}

function preparedTransactions() {
	const commit = 'banto-lab-commit';
	const rollback = 'banto-lab-rollback';
	const prepared = () =>
		sql(`SELECT gid, owner FROM pg_catalog.pg_prepared_xacts
			WHERE database=current_database() ORDER BY gid;`);
	const connections = () =>
		sql(`SELECT count(*) FROM pg_catalog.pg_stat_activity
			WHERE datname=current_database() AND pid<>pg_backend_pid();`);
	// safeguard.rs の待機条件と同様に、接続と準備済み取引を別々に確認する。
	const idle = () =>
		sql(`SELECT NOT EXISTS (SELECT FROM pg_catalog.pg_stat_activity
			WHERE datname=current_database() AND pid<>pg_backend_pid())
			AND NOT EXISTS (SELECT FROM pg_catalog.pg_prepared_xacts
			WHERE database=current_database());`);
	assert.equal(idle(), 't');
	for (const [site, gid] of [
		[7, commit],
		[8, rollback]
	]) {
		assert.equal(asWriter(site, `BEGIN; ${append(site)} PREPARE TRANSACTION '${gid}';`), 't');
	}
	// asWriter の psql は終了済み。新規ログインを禁止しても準備済み取引は残る。
	sql('ALTER ROLE writer_7 NOLOGIN; ALTER ROLE writer_8 NOLOGIN;');
	const both = `${commit}|writer_7\n${rollback}|writer_8`;
	assert.equal(connections(), '0');
	assert.equal(prepared(), both);
	assert.equal(idle(), 'f');
	stop(data);
	start(data);
	assert.equal(connections(), '0');
	assert.equal(prepared(), both);
	assert.equal(idle(), 'f');
	assert.equal(
		sql('SELECT site,generation,phase FROM lab.records WHERE site IN (7,8) ORDER BY site;'),
		'7|1|selected\n8|1|selected'
	);

	// 一時クラスタで作成した固定の GID だけを、管理接続から明示的に解消する。
	sql(`COMMIT PREPARED '${commit}';`);
	assert.equal(prepared(), `${rollback}|writer_8`);
	assert.equal(idle(), 'f');
	sql(`ROLLBACK PREPARED '${rollback}';`);
	assert.equal(prepared(), '');
	assert.equal(idle(), 't');
	sql('ALTER ROLE writer_7 LOGIN; ALTER ROLE writer_8 LOGIN;');
	verify(7, 'first');
	verify(8, 'selected');
	console.log(
		'PASS prepared transactions block cutover after disconnect and restart until resolved'
	);
}

function start(directory, endpoint = port) {
	// 旧パスワード拒否と単なる接続失敗を区別するため、試験サーバーの応答言語を固定する。
	ctl(
		directory,
		'-l',
		directory + '.log',
		'-o',
		'-h 127.0.0.1 -c lc_messages=C -c max_prepared_transactions=2 -p ' + endpoint,
		'start'
	);
	assert.equal(
		sql(
			"SELECT current_setting('fsync'),current_setting('synchronous_commit'),pg_is_in_recovery();",
			endpoint
		),
		'on|on|f'
	);
}
function stop(directory) {
	ctl(directory, '-m', 'fast', 'stop');
	assert(!existsSync(join(directory, 'postmaster.pid')));
}

function initializeCluster(directory, endpoint) {
	const credentials = endpoint === recordPort ? recordAdminEnv : env;
	writeFileSync(pw, credentials.PGPASSWORD + '\n', { mode: 0o600 });
	run('initdb', [
		'-D',
		directory,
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
	start(directory, endpoint);
}

function initialize(directory) {
	initializeCluster(directory, port);
	sql(setup);
	for (const site of sites) setPassword(site);
}

// 管理接続で観測した値を試験プロセスに保持する。永続的な信頼の根拠には使えない。
function observe() {
	const row =
		sql(`SELECT system_identifier, site, generation, operation, phase, encode(digest,'hex')
 FROM pg_control_system() CROSS JOIN lab.records WHERE site=5 ORDER BY generation DESC LIMIT 1;`);
	assert.match(row, /^\d+\|5\|(1\|10\|selected|2\|10\|opening)\|[0-9a-f]{64}$/);
	const [cluster, site, generation, operation, phase, digest] = row.split('|');
	return { cluster, record: { site, generation, operation, phase, digest } };
}

const recordReader = 'cutover_reader';
const recordWriter = 'cutover_writer';
const recordReaderEnv = { ...env, PGPASSWORD: randomBytes(32).toString('hex') };
const recordWriterEnv = { ...env, PGPASSWORD: randomBytes(32).toString('hex') };

function createRecordLogin(user, credentials, endpoint) {
	const result = spawnSync(join(bin, 'psql'), client(undefined, endpoint), {
		env: endpoint === recordPort ? recordAdminEnv : env,
		input: `CREATE ROLE ${user} LOGIN PASSWORD '${credentials.PGPASSWORD}';`,
		windowsHide: true,
		timeout: 10000,
		stdio: ['pipe', 'ignore', 'ignore']
	});
	assert.equal(result.status, 0, `Could not create test role ${user}`);
}

function assertRecordDenied(user, credentials, statement, sqlstate) {
	const result = spawnSync(
		join(bin, 'psql'),
		[...client(undefined, recordPort, user), '-v', 'VERBOSITY=verbose'],
		{ env: credentials, input: statement, encoding: 'utf8', windowsHide: true, timeout: 10000 }
	);
	assert.equal(result.status, sqlstate === '28P01' ? 2 : 3);
	assert.match(
		result.stderr,
		sqlstate === '28P01' ? /password authentication failed/ : new RegExp(`\\b${sqlstate}\\b`)
	);
}

function recordTuple(configuration) {
	const { site, generation, operation, phase, digest } = configuration.record;
	return [configuration.cluster, site, generation, operation, phase, digest].join('|');
}

// 試験用の判定。接続先と最新行を同じ読取りで取得し、失敗時はローカルの値で補わない。
function independentRecordDecision(
	expectedStore,
	configuration,
	endpoint = recordPort,
	checkpoint
) {
	let latest;
	try {
		latest = run(
			'psql',
			client(undefined, endpoint, recordReader),
			`SELECT system_identifier, source_id, site, generation, operation, phase, encode(digest,'hex')
			FROM pg_control_system() CROSS JOIN public.cutover_record WHERE site=5
			ORDER BY generation DESC LIMIT 1;`,
			false,
			recordReaderEnv
		);
	} catch {
		return 'unavailable';
	}
	const [store, ...values] = latest.split('|');
	if (store !== expectedStore) return 'wrong or empty store';
	if (checkpoint !== undefined && latest !== checkpoint) return 'different checkpoint';
	return values.join('|') === recordTuple(configuration) ? 'match' : 'different record';
}

function decisionWithCheckpoint(expectedStore, configuration, checkpointFile) {
	let checkpoint;
	try {
		checkpoint = readFileSync(checkpointFile, 'utf8');
	} catch {
		return 'checkpoint unavailable';
	}
	return decisionWithCheckpointValue(expectedStore, configuration, checkpoint);
}

function decisionWithCheckpointValue(expectedStore, configuration, checkpoint) {
	const match =
		/^(pending|confirmed)\|(\d+\|\d+\|5\|[12]\|10\|(?:selected|opening)\|[a-f0-9]{64})$/.exec(
			checkpoint
		);
	if (!match) return 'checkpoint invalid';
	const [, phase, record] = match;
	if (phase === 'pending') return 'checkpoint pending';
	return independentRecordDecision(expectedStore, configuration, recordPort, record);
}

async function decisionWithNetworkCheckpoint(expectedStore, configuration, checkpointUrl) {
	let checkpoint;
	try {
		const response = await fetch(checkpointUrl, {
			cache: 'no-store',
			redirect: 'error',
			signal: AbortSignal.timeout(3000)
		});
		if (!response.ok) return 'checkpoint unavailable';
		checkpoint = await response.text();
	} catch {
		return 'checkpoint unavailable';
	}
	return decisionWithCheckpointValue(expectedStore, configuration, checkpoint);
}

async function checkRecordConnectivity(store, latest, checkpoint) {
	// 構内の比較先を模擬する試験専用の HTTP サーバー。アドレスはループバックに限定する。
	let requests = 0;
	const server = createHttpServer((request, response) => {
		if (request.method !== 'GET' || request.url !== '/checkpoint') {
			response.writeHead(404).end();
			return;
		}
		requests++;
		try {
			const value = readFileSync(checkpoint, 'utf8');
			response.writeHead(200, { 'Cache-Control': 'no-store' }).end(value);
		} catch {
			response.writeHead(503).end();
		}
	});
	server.listen(0, '127.0.0.1');
	await once(server, 'listening');
	const checkpointUrl = `http://127.0.0.1:${server.address().port}/checkpoint`;
	const check = () => decisionWithNetworkCheckpoint(store, latest, checkpointUrl);
	try {
		assert.equal(await check(), 'match');
		assert.equal(requests, 1);

		stop(external);
		assert.equal(await check(), 'unavailable');
		assert.equal(requests, 2); // 比較先に届いても PostgreSQL への接続断を補えない。
		start(external, recordPort);
		assert.equal(await check(), 'match');
		assert.equal(requests, 3);
	} finally {
		await new Promise((resolve, reject) =>
			server.close((error) => (error ? reject(error) : resolve()))
		);
	}

	// 比較値ファイルと PostgreSQL は正常なまま、比較先への接続だけを失わせる。
	assert.equal(decisionWithCheckpoint(store, latest, checkpoint), 'match');
	assert.equal(await check(), 'checkpoint unavailable');
	console.log('PASS live checkpoint and record reads are both required without an Internet probe');
}

// 固定のファイル名を使い、親が作った試験専用ディレクトリの中だけで書き込む。
const checkpointWriterProgram = `
	import { closeSync, fsyncSync, openSync, renameSync, unlinkSync, writeFileSync, writeSync } from 'node:fs';

	const [boundary, value] = process.argv.slice(1);
	const recovering = boundary.startsWith('recovery-');
	if (recovering) writeFileSync('checkpoint.recovery', '', { flag: 'wx' });
	const split = Math.floor(value.length / 2);
	const temporary = openSync('checkpoint.next', 'wx');
	writeSync(temporary, value.slice(0, split));
	if (boundary !== 'partial') {
		writeSync(temporary, value.slice(split));
		fsyncSync(temporary);
		closeSync(temporary);
		if (boundary === 'replaced' || recovering) {
			renameSync('checkpoint.next', 'checkpoint');
		}
	}
	if (boundary === 'recovery-unlocked') unlinkSync('checkpoint.lock');
	process.stdout.write(boundary);
	setTimeout(() => process.exit(1), 15000);
`;

async function stopCheckpointWriter(directory, boundary, value, onReached) {
	const child = spawn(
		process.execPath,
		['--input-type=module', '-e', checkpointWriterProgram, boundary, value],
		{ cwd: directory, stdio: ['ignore', 'pipe', 'pipe'], timeout: 10000, windowsHide: true }
	);
	const closed = once(child, 'close');
	let errorOutput = '';
	child.stderr.setEncoding('utf8').on('data', (chunk) => {
		errorOutput += chunk;
	});
	try {
		const reached = await Promise.race([
			once(child.stdout, 'data').then(([value]) => value.toString()),
			closed.then(() => null)
		]);
		assert.equal(reached, boundary, errorOutput);
		onReached?.(child);
		assert.equal(child.kill('SIGKILL'), true);
		const [code, signal] = await closed;
		assert.equal(code, null);
		assert.equal(signal, 'SIGKILL');
		return child;
	} finally {
		if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
		await closed;
	}
}

async function checkCheckpointWriterInterruption(store, old, latest, pending, confirmed) {
	for (const boundary of ['partial', 'synced', 'replaced']) {
		const directory = mkdtempSync(join(root, 'checkpoint-writer-'));
		const canonical = join(directory, 'checkpoint');
		const temporary = join(directory, 'checkpoint.next');
		writeFileSync(canonical, pending, { flag: 'wx' });
		await stopCheckpointWriter(directory, boundary, confirmed);

		if (boundary === 'replaced') {
			assert.equal(existsSync(temporary), false);
			assert.equal(readFileSync(canonical, 'utf8'), confirmed);
			assert.equal(decisionWithCheckpoint(store, old, canonical), 'different record');
			assert.equal(decisionWithCheckpoint(store, latest, canonical), 'match');
		} else {
			const expected =
				boundary === 'partial' ? confirmed.slice(0, Math.floor(confirmed.length / 2)) : confirmed;
			assert.equal(readFileSync(temporary, 'utf8'), expected);
			assert.equal(readFileSync(canonical, 'utf8'), pending);
			assert.equal(decisionWithCheckpoint(store, latest, canonical), 'checkpoint pending');
			assert.equal(decisionWithCheckpoint(store, old, canonical), 'checkpoint pending');
		}
	}
	console.log('PASS forced writer exit before and after checkpoint replacement');
}

// 試験用の排他。正本の読み直しと置換を同じロックの下で行う。
const competingCheckpointWriter = `
	import { closeSync, existsSync, fsyncSync, openSync, readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
	import { once } from 'node:events';

	const [mode, expected, proposed] = process.argv.slice(1);
	let lock;
	try {
		lock = openSync('checkpoint.lock', 'wx');
	} catch (error) {
		if (error.code !== 'EEXIST') throw error;
		console.log('busy');
	}
	if (lock !== undefined) {
		try {
			if (existsSync('checkpoint.recovery')) {
				console.log('recovery busy');
			} else if (readFileSync('checkpoint', 'utf8') !== expected) {
				console.log('stale');
			} else {
				if (mode === 'hold') {
					console.log('locked');
					const deadline = setTimeout(() => process.exit(1), 15000);
					const [command] = await once(process.stdin, 'data');
					clearTimeout(deadline);
					if (command.toString() !== 'commit') throw new Error('Unexpected test command');
				}
				const next = openSync('checkpoint.next', 'wx');
				try {
					writeFileSync(next, proposed);
					fsyncSync(next);
				} finally {
					closeSync(next);
				}
				renameSync('checkpoint.next', 'checkpoint');
				console.log('written');
			}
		} finally {
			closeSync(lock);
			unlinkSync('checkpoint.lock');
		}
	}
`;

// 試験の親は自分が起動した子の終了をハンドルで確認できる。PID や経過時間で代用しない。
function recoverAbandonedCheckpoint(directory, owner, store, configuration, expectedPending) {
	if (owner?.signalCode !== 'SIGKILL') return 'owner exit not verified';
	if (!expectedPending.startsWith('pending|')) return 'unexpected state';
	const lock = join(directory, 'checkpoint.lock');
	const canonical = join(directory, 'checkpoint');
	const guard = join(directory, 'checkpoint.recovery');
	try {
		writeFileSync(guard, '', { flag: 'wx' });
	} catch (error) {
		if (error.code === 'EEXIST') return 'recovery busy';
		throw error;
	}
	try {
		if (!existsSync(lock) || readFileSync(canonical, 'utf8') !== expectedPending)
			return 'unexpected state';
		const confirmed = expectedPending.replace(/^pending\|/, 'confirmed|');
		const decision = decisionWithCheckpointValue(store, configuration, confirmed);
		if (decision !== 'match') return decision;

		// 後続の書き込みを残存ロックで止めたまま、正本を置換して確認する。
		const temporary = join(directory, 'checkpoint.next');
		writeFileSync(temporary, confirmed, { flag: 'wx', flush: true });
		renameSync(temporary, canonical);
		assert.equal(readFileSync(canonical, 'utf8'), confirmed);
		unlinkSync(lock);
		return 'recovered';
	} finally {
		unlinkSync(guard);
	}
}

// 試験の親だけが再開を指示し、保持した復旧ガードを使う。別の復旧は引き続き取得できない。
function resumeInterruptedRecovery(
	directory,
	recoveryOwner,
	store,
	configuration,
	confirmed,
	writerLockExpected
) {
	if (recoveryOwner?.signalCode !== 'SIGKILL') return 'recovery exit not verified';
	const lock = join(directory, 'checkpoint.lock');
	const guard = join(directory, 'checkpoint.recovery');
	const canonical = join(directory, 'checkpoint');
	if (
		!confirmed.startsWith('confirmed|') ||
		existsSync(lock) !== writerLockExpected ||
		!existsSync(guard) ||
		existsSync(join(directory, 'checkpoint.next')) ||
		readFileSync(canonical, 'utf8') !== confirmed
	) {
		return 'unexpected state';
	}
	const decision = decisionWithCheckpointValue(store, configuration, confirmed);
	if (decision !== 'match') return decision;
	// ガードだけが残る場合、別の書き込み役が取るロックは解除しない。
	if (writerLockExpected) unlinkSync(lock);
	unlinkSync(guard);
	return 'recovered';
}

async function checkInterruptedRecovery(
	directory,
	store,
	old,
	latest,
	fork,
	confirmed,
	contender,
	boundary
) {
	const lock = join(directory, 'checkpoint.lock');
	const guard = join(directory, 'checkpoint.recovery');
	const canonical = join(directory, 'checkpoint');
	const writerLockExpected = boundary === 'recovery-replaced';
	// 起動役を模擬する。比較値だけの照合の前に、同じ試験領域の排他状態を確認する。
	const startup = (configuration) =>
		existsSync(lock) || existsSync(guard)
			? 'recovery required'
			: decisionWithCheckpoint(store, configuration, canonical);
	const resume = (owner, configuration = latest) =>
		resumeInterruptedRecovery(
			directory,
			owner,
			store,
			configuration,
			confirmed,
			writerLockExpected
		);
	const assertBlocked = () => {
		assert.equal(existsSync(lock), writerLockExpected);
		assert.equal(existsSync(guard), true);
		assert.equal(readFileSync(canonical, 'utf8'), confirmed);
		assert.equal(contender(confirmed), writerLockExpected ? 'busy' : 'recovery busy');
		assert.equal(existsSync(lock), writerLockExpected);
		assert.equal(readFileSync(canonical, 'utf8'), confirmed);
		assert.equal(startup(old), 'recovery required');
		assert.equal(startup(latest), 'recovery required');
	};

	assert.equal(decisionWithCheckpointValue(store, latest, confirmed), 'match');
	const recoveryOwner = await stopCheckpointWriter(directory, boundary, confirmed, (owner) => {
		assert.equal(resume(owner), 'recovery exit not verified');
	});
	assert.equal(resume(null), 'recovery exit not verified');
	assert.equal(resume(recoveryOwner, fork), 'different record');
	assertBlocked();

	stop(external);
	try {
		assert.equal(resume(recoveryOwner), 'unavailable');
		assertBlocked();
	} finally {
		start(external, recordPort);
	}
	assert.equal(resume(recoveryOwner), 'recovered');
	assert.equal(existsSync(lock), false);
	assert.equal(existsSync(guard), false);
	assert.equal(readFileSync(canonical, 'utf8'), confirmed);
	assert.equal(contender(), 'stale');
	assert.equal(startup(old), 'different record');
	assert.equal(startup(latest), 'match');
	assert.equal(resume(recoveryOwner), 'unexpected state');
}

async function checkConcurrentCheckpointWriters(
	store,
	old,
	latest,
	fork,
	pending,
	confirmed,
	alternative
) {
	for (const scenario of ['normal', 'abandoned', 'recovery-replaced', 'recovery-unlocked']) {
		const directory = mkdtempSync(join(root, 'checkpoint-exclusive-'));
		const canonical = join(directory, 'checkpoint');
		const lock = join(directory, 'checkpoint.lock');
		writeFileSync(canonical, pending, { flag: 'wx' });
		const args = (mode, value, expected = pending) => [
			'--input-type=module',
			'-e',
			competingCheckpointWriter,
			mode,
			expected,
			value
		];
		const contender = (expected) => {
			const result = spawnSync(process.execPath, args('try', alternative, expected), {
				cwd: directory,
				encoding: 'utf8',
				windowsHide: true,
				timeout: 5000
			});
			assert.ifError(result.error);
			assert.equal(result.status, 0, result.stderr);
			return result.stdout.trim();
		};
		const owner = spawn(process.execPath, args('hold', confirmed), {
			cwd: directory,
			windowsHide: true,
			timeout: 12000
		});
		const closed = once(owner, 'close');
		let diagnostic = '';
		let inputError;
		owner.stderr.setEncoding('utf8').on('data', (chunk) => {
			diagnostic += chunk;
		});
		owner.stdin.on('error', (error) => {
			inputError = error;
		});
		try {
			const phase = await Promise.race([
				once(owner.stdout, 'data').then(([chunk]) => chunk.toString().trim()),
				closed.then(() => null)
			]);
			assert.equal(phase, 'locked', diagnostic);
			assert.equal(contender(), 'busy');
			assert.equal(readFileSync(canonical, 'utf8'), pending);
			assert.equal(existsSync(join(directory, 'checkpoint.next')), false);
			if (scenario !== 'normal') {
				assert.equal(
					recoverAbandonedCheckpoint(directory, owner, store, latest, pending),
					'owner exit not verified'
				);
				assert.equal(owner.kill('SIGKILL'), true);
				assert.deepEqual(await closed, [null, 'SIGKILL']);
				assert.equal(existsSync(lock), true);
				assert.equal(contender(), 'busy');
				assert.equal(readFileSync(canonical, 'utf8'), pending);
				if (scenario !== 'abandoned') {
					await checkInterruptedRecovery(
						directory,
						store,
						old,
						latest,
						fork,
						confirmed,
						contender,
						scenario
					);
					continue;
				}
				assert.equal(
					recoverAbandonedCheckpoint(directory, null, store, latest, pending),
					'owner exit not verified'
				);
				const guard = join(directory, 'checkpoint.recovery');
				writeFileSync(guard, '', { flag: 'wx' });
				assert.equal(
					recoverAbandonedCheckpoint(directory, owner, store, latest, pending),
					'recovery busy'
				);
				unlinkSync(guard);
				assert.equal(
					recoverAbandonedCheckpoint(directory, owner, store, latest, alternative),
					'unexpected state'
				);
				assert.equal(
					recoverAbandonedCheckpoint(directory, owner, store, fork, pending),
					'different record'
				);
				stop(external);
				assert.equal(
					recoverAbandonedCheckpoint(directory, owner, store, latest, pending),
					'unavailable'
				);
				assert.equal(contender(), 'busy');
				assert.equal(decisionWithCheckpoint(store, latest, canonical), 'checkpoint pending');
				assert.equal(readFileSync(canonical, 'utf8'), pending);
				start(external, recordPort);
				assert.equal(
					recoverAbandonedCheckpoint(directory, owner, store, latest, pending),
					'recovered'
				);
				assert.equal(existsSync(lock), false);
				assert.equal(contender(), 'stale');
				assert.equal(decisionWithCheckpoint(store, old, canonical), 'different record');
				assert.equal(decisionWithCheckpoint(store, latest, canonical), 'match');
			} else {
				owner.stdout.resume();
				owner.stdin.end('commit');
				assert.deepEqual(await closed, [0, null], diagnostic);
				assert.ifError(inputError);
				assert.equal(existsSync(lock), false);
				assert.equal(contender(), 'stale');
				assert.equal(readFileSync(canonical, 'utf8'), confirmed);
				assert.equal(existsSync(lock), false);
			}
		} finally {
			if (owner.exitCode === null && owner.signalCode === null) owner.kill('SIGKILL');
			await closed;
		}
	}
	console.log(
		'PASS concurrent checkpoint writers reject lock contention, stale writes and abandoned locks'
	);
	console.log('PASS abandoned lock recovery requires owner exit and a fresh matching record');
	console.log('PASS interrupted recovery keeps startup blocked until fresh external verification');
	console.log(
		'PASS a lone recovery guard blocks writers and startup until it can be safely removed'
	);
}

async function recordIdentity() {
	const old = observe();
	const config = join(root, 'startup.json');
	const configSnapshot = join(root, 'startup.snapshot.json');
	// 試験ではこのファイルを復元しない。本番の保護領域を模擬する。
	const checkpoint = join(root, 'independent-checkpoint');
	writeFileSync(config, JSON.stringify(old));
	cpSync(config, configSnapshot);
	const readConfig = () => JSON.parse(readFileSync(config, 'utf8'));
	initializeCluster(external, recordPort);
	const store = sql('SELECT system_identifier FROM pg_control_system();', recordPort);
	assert.match(store, /^\d+$/);
	assert.notEqual(store, old.cluster);
	const createRecord = `CREATE TABLE public.cutover_record (
		source_id text NOT NULL, site int NOT NULL, generation bigint NOT NULL,
		operation int NOT NULL, phase text NOT NULL, digest bytea NOT NULL,
		PRIMARY KEY (site, generation));`;
	sql(createRecord, recordPort);
	createRecordLogin(recordReader, recordReaderEnv, recordPort);
	createRecordLogin(recordWriter, recordWriterEnv, recordPort);
	const grantReader = `GRANT SELECT ON public.cutover_record TO ${recordReader};
		GRANT EXECUTE ON FUNCTION pg_catalog.pg_control_system() TO ${recordReader};`;
	sql(grantReader, recordPort);
	sql(
		`BEGIN;
		CREATE ROLE cutover_owner NOLOGIN;
		ALTER TABLE public.cutover_record OWNER TO cutover_owner;
		CREATE FUNCTION public.append_opening(expected bigint, expected_source text, next_digest bytea)
		RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog AS $$
			INSERT INTO public.cutover_record
			SELECT source_id,site,generation+1,operation,'opening',next_digest
			FROM public.cutover_record WHERE site=5 AND generation=expected
				AND source_id=expected_source AND phase='selected'
				AND octet_length(next_digest)=32
			ON CONFLICT (site,generation) DO NOTHING
			RETURNING generation;
		$$;
		ALTER FUNCTION public.append_opening(bigint,text,bytea) OWNER TO cutover_owner;
		REVOKE ALL ON FUNCTION public.append_opening(bigint,text,bytea) FROM PUBLIC;
		GRANT EXECUTE ON FUNCTION public.append_opening(bigint,text,bytea) TO ${recordWriter};
		COMMIT;`,
		recordPort
	);
	assert.equal(independentRecordDecision(store, old), 'wrong or empty store');
	// 観測済みの識別子は observe の数値検査を通過している。
	sql(
		`INSERT INTO public.cutover_record VALUES ('${old.cluster}',5,1,10,'selected',sha256('selected'));`,
		recordPort
	);
	assert.equal(independentRecordDecision(store, readConfig()), 'match');
	assertRecordDenied('lab', env, 'SELECT 1;', '28P01');
	assertRecordDenied(recordReader, recordReaderEnv, 'DELETE FROM public.cutover_record;', '42501');
	assertRecordDenied(
		recordReader,
		recordReaderEnv,
		"SELECT public.append_opening(1, 'x', sha256('first'));",
		'42501'
	);
	assert.equal(
		run(
			'psql',
			client(undefined, recordPort, recordWriter),
			"SELECT has_table_privilege(current_user, 'public.cutover_record', 'INSERT');",
			false,
			recordWriterEnv
		),
		'f'
	);
	for (const statement of [
		// 新しい主キーを固定値で指定し、SELECT 権限や主キーの重複に依存させない。
		`INSERT INTO public.cutover_record VALUES ('${old.cluster}',5,99,10,'opening',sha256('first'));`,
		'UPDATE public.cutover_record SET generation=9;',
		'DELETE FROM public.cutover_record;',
		'TRUNCATE public.cutover_record;'
	])
		assertRecordDenied(recordWriter, recordWriterEnv, statement, '42501');
	stop(external);
	cpSync(external, externalSnapshot, { recursive: true, errorOnExist: true, force: false });
	start(external, recordPort);
	stop(data);
	// 停止済みの試験専用クラスタだけを複製し、元の領域は上書きしない。
	cpSync(data, snapshot, { recursive: true, errorOnExist: true, force: false });
	start(data);
	assert.deepEqual(observe(), old);
	// 新しい組の更新意図を先に書き、正本に変更がなくても旧構成の起動を止める。
	const proposed = {
		...old,
		record: {
			...old.record,
			generation: '2',
			phase: 'opening',
			digest: createHash('sha256').update('first').digest('hex')
		}
	};
	const proposedCheckpoint = `${store}|${recordTuple(proposed)}`;
	const pending = `pending|${proposedCheckpoint}`;
	writeFileSync(checkpoint, `confirmed|${store}|${recordTuple(old)}`);
	assert.equal(decisionWithCheckpoint(store, readConfig(), checkpoint), 'match');
	writeFileSync(checkpoint, pending);
	assert.equal(independentRecordDecision(store, readConfig()), 'match');
	assert.equal(decisionWithCheckpoint(store, readConfig(), checkpoint), 'checkpoint pending');

	const openRecord = (expected, source = old.cluster, digest = 'first') =>
		run(
			'psql',
			client(undefined, recordPort, recordWriter),
			`SELECT public.append_opening(${expected}, '${source}', sha256('${digest}'));`,
			false,
			recordWriterEnv
		);
	assert.equal(openRecord(2), '');
	assert.equal(openRecord(1, store), '');
	assert.equal(openRecord(1), '2');
	assert.equal(openRecord(1), '');
	assert.equal(independentRecordDecision(store, readConfig()), 'different record');
	assert.equal(independentRecordDecision(store, proposed), 'match');
	assert.equal(decisionWithCheckpoint(store, proposed, checkpoint), 'checkpoint pending');

	// 追記後かつ確認前に正本が巻き戻ると旧設定と再び一致する。更新中の間はどちらも起動しない。
	stop(external);
	start(externalSnapshot, recordPort);
	assert.equal(independentRecordDecision(store, readConfig()), 'match');
	assert.equal(independentRecordDecision(store, proposed), 'different record');
	assert.equal(decisionWithCheckpoint(store, readConfig(), checkpoint), 'checkpoint pending');
	stop(externalSnapshot);
	start(external, recordPort);
	assert.equal(independentRecordDecision(store, proposed), 'match');

	// 試験では担当者による照合を模擬し、更新中の記録と正本の全項目が一致してから確定する。
	assert.equal(readFileSync(checkpoint, 'utf8'), pending);
	writeFileSync(checkpoint, `confirmed|${proposedCheckpoint}`);
	assert.equal(decisionWithCheckpoint(store, readConfig(), checkpoint), 'different record');
	await lostCommitReply();
	const latest = observe();
	assert.deepEqual(latest, proposed);
	writeFileSync(config, JSON.stringify(latest));
	assert.equal(independentRecordDecision(store, readConfig()), 'match');
	assert.equal(decisionWithCheckpoint(store, readConfig(), checkpoint), 'match');
	assert.equal(
		decisionWithCheckpoint(store, readConfig(), checkpoint + '.missing'),
		'checkpoint unavailable'
	);
	const invalidCheckpoint = checkpoint + '.invalid';
	writeFileSync(invalidCheckpoint, 'confirmed|');
	assert.equal(
		decisionWithCheckpoint(store, readConfig(), invalidCheckpoint),
		'checkpoint invalid'
	);
	assert.equal(latest.cluster, old.cluster);
	assert.equal(old.record.phase, 'selected');
	assert.equal(latest.record.phase, 'opening');
	stop(data);

	start(snapshot);
	cpSync(configSnapshot, config);
	// 設定側も古い値に戻ると一致してしまう。クラスタ ID だけでは鮮度を保証できない。
	const restored = observe();
	assert.deepEqual(restored, old);
	assert.equal(restored.cluster, latest.cluster);
	assert.equal(restored.record.generation, '1');
	assert.equal(latest.record.generation, '2');
	assert.deepEqual(readConfig(), restored);
	assert.equal(independentRecordDecision(store, readConfig()), 'different record');
	stop(external);
	assert.equal(independentRecordDecision(store, readConfig()), 'unavailable');
	assert.equal(decisionWithCheckpoint(store, latest, checkpoint), 'unavailable');
	start(external, recordPort);
	assert.equal(independentRecordDecision(store, readConfig()), 'different record');
	assert.equal(asWriter(5, append(5, 'second')), 't');
	const fork = observe();
	verify(5, 'second');
	assert.deepEqual(fork, { ...latest, record: { ...latest.record, digest: fork.record.digest } });
	assert.notEqual(fork.record.digest, latest.record.digest);
	assert.equal(independentRecordDecision(store, fork), 'different record');
	stop(snapshot);

	initialize(other);
	assert.equal(asWriter(5, append(5)), 't');
	const replacement = observe();
	assert.deepEqual(replacement.record, latest.record);
	assert.notEqual(replacement.cluster, latest.cluster);
	// 別サーバーが同一内容の記録を返しても、登録した保存先と一致しない。
	sql(createRecord);
	createRecordLogin(recordReader, recordReaderEnv, port);
	sql(grantReader);
	sql(
		`INSERT INTO public.cutover_record VALUES ('${old.cluster}',5,2,10,'opening',sha256('first'));`
	);
	assert.equal(independentRecordDecision(store, latest, port), 'wrong or empty store');
	assert.equal(independentRecordDecision(store, latest), 'match');

	// 正本が同じ識別子と認証情報の古いコピーに置換された場合を再現する。
	stop(external);
	start(externalSnapshot, recordPort);
	assert.equal(sql('SELECT system_identifier FROM pg_control_system();', recordPort), store);
	assert.deepEqual(readConfig(), old);
	assert.equal(independentRecordDecision(store, readConfig()), 'match');
	assert.equal(decisionWithCheckpoint(store, readConfig(), checkpoint), 'different checkpoint');
	// 古いコピーが同じ世代まで進んでも、独立した確定記録の内容に一致する必要がある。
	assert.equal(openRecord(1, old.cluster, 'second'), '2');
	assert.equal(independentRecordDecision(store, fork), 'match');
	assert.equal(decisionWithCheckpoint(store, fork, checkpoint), 'different checkpoint');
	stop(externalSnapshot);
	start(external, recordPort);
	assert.equal(decisionWithCheckpoint(store, latest, checkpoint), 'match');
	console.log('PASS rollback, divergent digest and replacement cluster on the same port');
	console.log('PASS external record credentials, read-only verification and restricted append');
	console.log(
		'PASS independent latest record survives restore and rejects unavailable or wrong store'
	);
	console.log(
		'PASS separate checkpoint rejects rollback and divergence of the record store itself'
	);
	console.log('PASS pending and confirmed checkpoints block startup at each update boundary');
	await checkRecordConnectivity(store, latest, checkpoint);
	await checkCheckpointWriterInterruption(
		store,
		old,
		latest,
		pending,
		`confirmed|${proposedCheckpoint}`
	);
	await checkConcurrentCheckpointWriters(
		store,
		old,
		latest,
		fork,
		pending,
		`confirmed|${proposedCheckpoint}`,
		`confirmed|${store}|${recordTuple(fork)}`
	);
}

// 試験と停止の両方が失敗しても、最初の例外を上書きしない。
const failures = [];
const clusters = [data, snapshot, other, external, externalSnapshot];
try {
	initialize(data);
	permissions();
	await race(1, true);
	await race(2, false);
	lostResult();
	loginLifecycle();
	await revokeSessions();
	preparedTransactions();
	await recordIdentity();
} catch (error) {
	failures.push(error);
}
for (const directory of clusters) {
	try {
		if (existsSync(join(directory, 'postmaster.pid'))) stop(directory);
	} catch (error) {
		failures.push(new Error(`Failed to stop test cluster: ${directory}`, { cause: error }));
	}
}
try {
	const live = clusters.filter((dir) => existsSync(join(dir, 'postmaster.pid')));
	if (live.length)
		throw new Error(`Kept test directory ${root}, PID files remain in ${live.join(', ')}`);
	if (!root.startsWith(prefix) || realpathSync(root) !== root)
		throw new Error(`Kept test directory ${root}, path validation failed`);
	rmSync(root, { recursive: true, force: true });
} catch (error) {
	failures.push(error);
}
if (failures.length === 1) throw failures[0];
if (failures.length > 1) throw new AggregateError(failures, 'PostgreSQL lab and cleanup failures');
