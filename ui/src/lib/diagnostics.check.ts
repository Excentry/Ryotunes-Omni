import { formatLogBytes, formatLogTime, logsAsText } from './diagnostics.ts';

function ok(condition: boolean, message: string): void {
	if (!condition) throw new Error(message);
}

ok(formatLogBytes(0) === '0 B', 'empty file');
ok(formatLogBytes(512) === '512 B', 'bytes');
ok(formatLogBytes(2048) === '2 KB', 'kilobytes');
ok(formatLogBytes(2 * 1024 * 1024) === '2.0 MB', 'rotation cap shown in megabytes');
ok(formatLogTime(0) === '', 'missing timestamp renders empty');
ok(/^\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(formatLogTime(1_790_277_123_456)), 'local month-day time');

const text = logsAsText([
	{ ts: 1_790_277_123_456, level: 'error', source: 'host', target: 'resolve', message: 'stream failed' },
	{ ts: 1_790_277_124_000, level: 'warn', source: 'client', target: 'ui', message: 'retrying' }
]);
const lines = text.split('\n');
ok(lines.length === 2, 'one line per entry');
ok(lines[0] === '2026-09-24T19:12:03.456Z [error] host resolve: stream failed', 'matches the backend file line shape');
ok(lines[1].endsWith('[warn] client ui: retrying'), 'keeps entry order');
ok(logsAsText([]) === '', 'empty list copies nothing');

console.log('ok');
