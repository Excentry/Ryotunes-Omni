export type LogLevelFilter = 'all' | 'warn' | 'error';
export type LogSourceFilter = 'all' | 'host' | 'client';

export interface LogLine {
	ts: number;
	level: string;
	source: string;
	target: string;
	message: string;
}

export const LOG_FETCH_LIMIT = 500;
export const LOG_VISIBLE_LIMIT = 200;

const pad = (n: number) => String(n).padStart(2, '0');

export function formatLogTime(ts: number): string {
	if (!ts) return '';
	const d = new Date(ts);
	return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function formatLogBytes(n: number): string {
	if (!n) return '0 B';
	if (n < 1024) return `${n} B`;
	if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
	return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}

export function logsAsText(entries: readonly LogLine[]): string {
	return entries
		.map((e) => `${new Date(e.ts).toISOString()} [${e.level}] ${e.source} ${e.target}: ${e.message}`)
		.join('\n');
}
