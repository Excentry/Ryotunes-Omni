import type { DownloadJob, DownloadTools } from './api.ts';
import {
	INSTALL_COMMANDS,
	canRetryJob,
	collectionEntries,
	failureSuggestsUpdate,
	jobStatusLabel,
	missingToolCommands,
	orderJobs,
	ytDlpAgeDays,
	ytDlpLooksStale
} from './downloads.ts';

function ok(condition: boolean, message: string): void {
	if (!condition) throw new Error(message);
}

const tool = (version: string | null) => ({ path: version ? 'C:\\tools\\x.exe' : null, version });
const tools = (yt: string | null, ff: string | null): DownloadTools => ({
	ready: !!yt && !!ff,
	ytDlp: tool(yt),
	ffmpeg: tool(ff)
});

ok(missingToolCommands(null).length === 0, 'unknown tool state suggests nothing');
ok(missingToolCommands(tools('2026.12.06', 'ffmpeg version 9.1')).length === 0, 'ready tools need nothing');
const both = missingToolCommands(tools(null, null));
ok(both.length === 2 && both[0] === INSTALL_COMMANDS.ytDlp && both[1] === INSTALL_COMMANDS.ffmpeg, 'yt-dlp first, then FFmpeg');
ok(missingToolCommands(tools('2026.12.06', null))[0] === INSTALL_COMMANDS.ffmpeg, 'only the missing tool');
ok(INSTALL_COMMANDS.ytDlp.includes('--exact') && INSTALL_COMMANDS.ffmpeg.includes('--exact'), 'ids are matched exactly');

const job = (id: string, status: DownloadJob['status'], progress = 0): DownloadJob => ({
	id,
	videoId: 'jNQXAC9IVRw',
	title: id,
	artists: '',
	thumbnail: '',
	status,
	progress,
	source: 'YouTube',
	createdAt: 1
});
const newestFirst = [job('d', 'failed'), job('c', 'queued'), job('b', 'downloading', 41.6), job('a', 'completed')];
const { active, history } = orderJobs(newestFirst);
ok(active.map((j) => j.id).join() === 'b,c', 'active work in queue order');
ok(history.map((j) => j.id).join() === 'd,a', 'history newest first');
ok(jobStatusLabel(job('x', 'downloading', 41.6)) === '42%', 'progress rounded');
ok(jobStatusLabel(job('x', 'downloading', 140)) === '100%', 'progress clamped');
ok(canRetryJob(job('x', 'failed')) && canRetryJob(job('x', 'cancelled')), 'failed and cancelled retry');
ok(!canRetryJob(job('x', 'completed')) && !canRetryJob(job('x', 'queued')), 'others do not retry');

const now = new Date(Date.UTC(2026, 11, 9));
ok(ytDlpAgeDays('2026.12.06', now) === 3, 'age from the release date in the version');
ok(ytDlpAgeDays('ffmpeg version 9.1', now) === null, 'non-date versions have no age');
ok(!ytDlpLooksStale('2026.12.06', now), 'recent release is fine');
ok(ytDlpLooksStale('2026.11.01', now), 'five-week-old release is stale');
ok(!ytDlpLooksStale(null, now), 'missing tool is not stale, it is missing');
const failed = (error: string) => ({ ...job('f', 'failed'), error });
ok(failureSuggestsUpdate(failed('ERROR: [youtube] abc: Sign in to confirm you are not a bot')), 'bot check suggests update');
ok(failureSuggestsUpdate(failed('ERROR: unable to extract nsig function')), 'nsig failure suggests update');
ok(!failureSuggestsUpdate(failed('Download cancelled.')), 'cancellation does not');
ok(!failureSuggestsUpdate({ ...job('q', 'queued'), error: '[youtube]' }), 'only failed jobs');

const songs = [
	{ video_id: 'jNQXAC9IVRw', title: 'Zoo', artists: 'jawed', thumbnail: 'https://i.ytimg.com/x.jpg' },
	{ video_id: 'LOCAL:C:\\Music\\a.flac', title: 'Local', artists: 'me' },
	{ video_id: 'RYOTUNES_RADIO:abc', title: 'Radio', artists: '' },
	{ video_id: 'sc:track:42', title: 'Cloud', artists: 'sc' }
];
const entries = collectionEntries(songs, 'My mix', 'playlist');
ok(entries.map((e) => e.videoId).join() === 'jNQXAC9IVRw,sc:track:42', 'local files and radio are left out');
ok(entries.every((e) => e.collection === 'My mix' && e.collectionKind === 'playlist'), 'entries carry the collection');
ok(entries[1].thumbnail === '', 'missing thumbnail becomes empty');

console.log('ok');
