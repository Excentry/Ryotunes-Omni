import type { CollectionEntry, DownloadJob, DownloadTools, SongItem } from './api.ts';

const NOT_DOWNLOADABLE = /^(LOCAL:|RYOTUNES_RADIO:)/;

/** Batch entries for an album or playlist; local files and radio stations are left out. */
export function collectionEntries(
	items: readonly SongItem[],
	collection: string,
	kind: 'album' | 'playlist'
): CollectionEntry[] {
	return items
		.filter((item) => item.video_id && !NOT_DOWNLOADABLE.test(item.video_id))
		.map((item) => ({
			videoId: item.video_id,
			title: item.title,
			artists: item.artists ?? '',
			thumbnail: item.thumbnail ?? '',
			collection,
			collectionKind: kind
		}));
}

/** winget package ids checked against the winget source on 2026-12-09. */
export const INSTALL_COMMANDS = {
	ytDlp: 'winget install --id yt-dlp.yt-dlp --exact',
	ffmpeg: 'winget install --id Gyan.FFmpeg --exact'
} as const;

/** The install commands for whatever is missing, in the order a user should run them. */
export function missingToolCommands(tools: DownloadTools | null): string[] {
	if (!tools) return [];
	const out: string[] = [];
	if (!tools.ytDlp.version) out.push(INSTALL_COMMANDS.ytDlp);
	if (!tools.ffmpeg.version) out.push(INSTALL_COMMANDS.ffmpeg);
	return out;
}

/** yt-dlp versions are release dates (`2026.12.06`). YouTube changes break older releases often,
 * so after two weeks the app suggests updating. */
export const YT_DLP_STALE_DAYS = 14;

export function ytDlpAgeDays(version: string | null, now: Date): number | null {
	const match = version?.match(/^(\d{4})\.(\d{2})\.(\d{2})/);
	if (!match) return null;
	const released = Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
	return Math.floor((now.getTime() - released) / 86_400_000);
}

export const ytDlpLooksStale = (version: string | null, now: Date) =>
	(ytDlpAgeDays(version, now) ?? 0) > YT_DLP_STALE_DAYS;

/** Failures that usually mean yt-dlp no longer understands YouTube and an update fixes it. */
const OUTDATED_EXTRACTOR = /\[youtube\]|sign in to confirm|nsig|signature extraction|requested format is not available|HTTP Error 403|unable to extract/i;

export const failureSuggestsUpdate = (job: DownloadJob) =>
	job.status === 'failed' && !!job.error && OUTDATED_EXTRACTOR.test(job.error);

export const isActiveJob = (job: DownloadJob) => job.status === 'queued' || job.status === 'downloading';
export const canRetryJob = (job: DownloadJob) => job.status === 'failed' || job.status === 'cancelled';

/** Active work first (in queue order), then history newest first. Input is newest first. */
export function orderJobs(jobs: readonly DownloadJob[]): { active: DownloadJob[]; history: DownloadJob[] } {
	return {
		active: jobs.filter(isActiveJob).reverse(),
		history: jobs.filter((job) => !isActiveJob(job))
	};
}

export function jobStatusLabel(job: DownloadJob): string {
	switch (job.status) {
		case 'queued':
			return 'Waiting';
		case 'downloading':
			return `${Math.max(0, Math.min(100, Math.round(job.progress)))}%`;
		case 'completed':
			return 'Saved';
		case 'failed':
			return 'Failed';
		case 'cancelled':
			return 'Cancelled';
	}
}
