import { getCapabilities } from '$lib/api';

/** Optional behaviours this server supports. An unreachable server supports none. */
export async function loadServerCapabilities(): Promise<string[]> {
	const { data } = await getCapabilities();
	return data?.capabilities ?? [];
}
