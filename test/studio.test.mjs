import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const script = readFileSync(new URL('../src-tauri/src/studio.js', import.meta.url), 'utf8');

async function run(respond, config = { CHANNEL_ID: 'UC1' }) {
  const context = {
    crypto, TextEncoder,
    document: { cookie: 'a=b; SAPISID=secret' },
    ytcfg: { get: (k) => config[k] },
    fetch: async (url, init) => respond(url, JSON.parse(init.body)),
  };
  context.window = context;
  vm.createContext(context);
  for (let i = 0; i < 50; i++) {
    const out = vm.runInContext(script, context);
    if (out) return JSON.parse(out);
    await new Promise((r) => setTimeout(r, 5));
  }
  return null;
}
const ok = (body) => ({ ok: true, json: async () => body });
const channel = { channels: [{ title: 'Me', metric: { subscriberCount: '12300' } }] };
const stats = { results: [
  { key: 'views', value: { resultTable: {
    dimensionColumns: [{ strings: { values: ['u', 'a'] } }],
    metricColumns: [
      { counts: { values: [9000, 8210] } },
    ],
  } } },
  { key: 'subscribers', value: { resultTable: { metricColumns: [{ counts: { values: [12347] } }] } } },
] };
const PUBLIC = 'VIDEO_PRIVACY_PUBLIC';

test('uses analytics totals for every page of public videos', async () => {
  const data = await run((url, body) => {
    if (url.includes('get_creator_channels')) return ok(channel);
    if (url.includes('yta_web/join')) return ok(stats);
    if (!body.pageToken) return ok({
      videos: [
        { videoId: 'a', title: 'A', privacy: PUBLIC, publicMetrics: { likeCount: '82' } },
        { videoId: 'u', title: 'Unlisted', privacy: 'VIDEO_PRIVACY_UNLISTED' },
      ],
      nextPageToken: 'p2',
    });
    return ok({ videos: [{ videoId: 'b', title: 'B', privacy: PUBLIC }] });
  });
  assert.deepEqual(data, {
    channel: 'Me', subscribers: 12347, label: '12,347',
    videos: [{ title: 'A', views: 8210, likes: 82 }, { title: 'B', views: 0, likes: null }],
  });
});

test('reports failures instead of a made-up count', async () => {
  assert.match((await run(() => ({ ok: false, status: 401 }))).error, /401/);
  const failed = { value: { failure: { errorCode: 'INVALID_ARGUMENT' } } };
  assert.match((await run(() => ok({ results: [{ key: 'subscribers', ...failed }] }))).error, /No subscriber count/);
  assert.match((await run(() => ok({ results: [stats.results[1], { key: 'views', ...failed }] }))).error, /No view counts/);
});

test('waits while Studio is still loading', async () => {
  assert.equal(await run(() => ok(channel), {}), null);
});
