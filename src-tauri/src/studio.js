// Runs inside the signed-in studio.youtube.com page. Rust evaluates this once a second:
// it returns '' until a result is ready, then that result once, as a JSON string.
(() => {
  const cfg = (k) => window.ytcfg?.get?.(k);
  if (!cfg('CHANNEL_ID')) return '';

  async function post(path, body) {
    const origin = 'https://studio.youtube.com';
    const sid = document.cookie.match(/(?:^|; )(?:SAPISID|__Secure-3PAPISID)=([^;]+)/)?.[1];
    if (!sid) throw new Error('Studio session cookie is missing. Sign in again.');
    const now = Math.floor(Date.now() / 1000);
    const digest = await crypto.subtle.digest('SHA-1', new TextEncoder().encode(`${now} ${sid} ${origin}`));
    const hash = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
    const delegation = cfg('INNERTUBE_CONTEXT_SERIALIZED_DELEGATION_CONTEXT');
    const res = await fetch(`/youtubei/v1/${path}?alt=json`, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `SAPISIDHASH ${now}_${hash}`,
        'X-Origin': origin,
        'X-Goog-AuthUser': String(cfg('SESSION_INDEX') ?? 0),
        ...(delegation && { 'X-Youtube-Delegation-Context': delegation }),
      },
      body: JSON.stringify({
        ...body,
        context: {
          client: { clientName: 62, clientVersion: cfg('INNERTUBE_CLIENT_VERSION'), hl: 'en', gl: 'US' },
          user: {
            onBehalfOfUser: cfg('DELEGATED_SESSION_ID') || undefined,
            serializedDelegationContext: delegation || undefined,
          },
        },
      }),
    });
    if (!res.ok) throw new Error(`YouTube Studio returned ${res.status} for ${path}`);
    return res.json();
  }

  // Lifetime totals as Studio's dashboard and Insights show them. The channel and video records
  // carry the public counters instead, which are rounded (subscribers) or hours behind (views).
  async function analytics(channelId) {
    const query = (metric, extra) => ({
      dimensions: [],
      metrics: [{ type: metric }],
      restricts: [{ dimension: { type: 'USER' }, inValues: [channelId] }],
      orders: [],
      timeRange: { unboundedRange: {} },
      currency: 'USD',
      returnDataInNewFormat: true,
      ...extra,
    });
    const { results } = await post('yta_web/join', {
      nodes: [
        { key: 'subscribers', value: { query: query('SUBSCRIBERS_NET_CHANGE') } },
        { key: 'views', value: { query: query('EXTERNAL_VIEWS', {
          dimensions: [{ type: 'VIDEO' }],
          orders: [{ metric: { type: 'EXTERNAL_VIEWS' }, direction: 'ANALYTICS_ORDER_DIRECTION_DESC' }],
          limit: { pageSize: 10000, pageOffset: 0 },
        }) } },
      ],
    });
    const table = (key) => results?.find((r) => r.key === key)?.value?.resultTable;
    const counts = (key) => table(key)?.metricColumns?.[0]?.counts?.values;
    const subscribers = Number(counts('subscribers')?.[0]);
    if (!Number.isFinite(subscribers)) throw new Error('No subscriber count in the Studio response');
    if (!table('views')) throw new Error('No view counts in the Studio response');
    const ids = table('views').dimensionColumns?.[0]?.strings?.values ?? [];
    return { subscribers, views: new Map(ids.map((id, i) => [id, Number(counts('views')[i])])) };
  }

  async function load() {
    const channelId = cfg('CHANNEL_ID');
    const [{ subscribers, views }, { channels }] = await Promise.all([
      analytics(channelId),
      post('creator/get_creator_channels', { channelIds: [channelId], mask: { channelId: true, title: true } }),
    ]);

    const videos = [];
    let pageToken;
    // shortcut: newest 500 videos only, raise the page limit if the channel outgrows it
    for (let page = 0; page < 10; page++) {
      const res = await post('creator/list_creator_videos', {
        filter: { and: { operands: [{ channelIdIs: { value: channelId } }] } },
        order: 'VIDEO_ORDER_DISPLAY_TIME_DESC',
        pageSize: 50,
        pageToken,
        mask: { videoId: true, title: true, privacy: true, publicMetrics: { all: true } },
      });
      for (const v of res.videos ?? []) {
        if (v.privacy !== 'VIDEO_PRIVACY_PUBLIC') continue;
        // Analytics leaves out videos nobody has watched yet.
        videos.push({
          title: v.title ?? v.videoId,
          views: views.get(v.videoId) ?? 0,
          // Unlike views, the public like counter runs slightly ahead of analytics.
          likes: v.publicMetrics?.likeCount === undefined ? null : Number(v.publicMetrics.likeCount),
        });
      }
      pageToken = res.nextPageToken;
      if (!pageToken) break;
    }
    return { channel: channels?.[0]?.title ?? 'Your channel', subscribers, label: subscribers.toLocaleString('en-US'), videos };
  }

  if (window.__counter === undefined) {
    window.__counter = '';
    load().then(
      (data) => { window.__counter = JSON.stringify(data); },
      (e) => { window.__counter = JSON.stringify({ error: e.message }); },
    );
  }
  const result = window.__counter;
  if (result) window.__counter = undefined;
  return result;
})();
