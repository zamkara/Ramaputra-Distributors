// Given when the app is built (`electrobun.config.ts` defines them, from build.sh's environment): nothing of the website or
// the releases is written in the source.
declare const RPD_UPSTREAM_URL: string;
declare const RPD_RELEASE_REPO: string;
declare const RPD_RELEASE_BASE: string;
declare const RPD_VERSION_NAME: string;

/** The website, without a trailing slash. Its origin is the only one the window may show and the bridge may answer. */
export const SITE = RPD_UPSTREAM_URL;
export const VERSION = RPD_VERSION_NAME;
export const RELEASES = { repo: RPD_RELEASE_REPO, base: RPD_RELEASE_BASE };
