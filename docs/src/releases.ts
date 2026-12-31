// The files of retro-mugen's releases, read from GitHub. The site reads them when it is written, and
// the browser reads them again when a page opens, because the site can be older than a release.

interface Release {
	draft: boolean;
	prerelease: boolean;
	assets: { name: string; browser_download_url: string }[];
}

export interface ReleaseFile {
	address: string;
	version: string;
}

const RELEASES = 'https://api.github.com/repos/jefersondaniel/retro-mugen/releases?per_page=10';

/** The published releases, newest first; none if GitHub doesn't answer. */
export async function readReleases(): Promise<Release[]> {
	try {
		const answer = await fetch(RELEASES);
		if (!answer.ok) return [];
		const releases: Release[] = await answer.json();
		return releases.filter((release) => !release.draft && !release.prerelease);
	} catch {
		return [];
	}
}

/**
 * The newest file whose name after `retro-mugen-vX.Y.Z-` is `file`. A release can lack a platform's
 * file, so it isn't always in the newest release.
 */
export function newestFile(releases: Release[], file: string): ReleaseFile | undefined {
	for (const asset of releases.flatMap((release) => release.assets)) {
		const version = asset.name.match(/^retro-mugen-v(\d+\.\d+\.\d+)-(.+)$/);
		if (version?.[2] === file) return { address: asset.browser_download_url, version: version[1] };
	}
	return undefined;
}
