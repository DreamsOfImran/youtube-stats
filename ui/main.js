const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

function setRefreshing(on) {
  document.querySelector('main').classList.toggle('refreshing', on);
  $('refresh').disabled = on;
  if (on) $('updated').textContent = 'Refreshing…';
}

function render(s) {
  const loaded = s.label !== undefined;
  if (!loaded && !s.signedOut && !s.error) return; // first refresh still running
  setRefreshing(false);
  $('header').hidden = $('videos').hidden = !loaded;
  $('message').hidden = loaded;
  $('signin').hidden = !s.signedOut;
  $('text').textContent = s.signedOut
    ? 'Sign in once to read your exact subscriber count from YouTube Studio.'
    : 'No data yet.';
  $('error').hidden = !s.error;
  $('error').textContent = s.error ?? '';
  $('updated').textContent = loaded ? `Updated ${new Date(s.updatedAt).toLocaleTimeString([], { timeStyle: 'short' })}` : '';
  if (!loaded) return;

  $('channel').textContent = s.channel;
  const unit = document.createElement('small');
  unit.textContent = s.subscribers === 1 ? ' subscriber' : ' subscribers';
  $('count').replaceChildren(s.label, unit);
  $('videos').replaceChildren(...s.videos.map((v) => {
    const row = document.createElement('li');
    const title = document.createElement('span');
    const views = document.createElement('b');
    title.textContent = title.title = v.title;
    views.textContent = `${v.views.toLocaleString('en-US')} ${v.views === 1 ? 'view' : 'views'}`;
    const likes = document.createElement('b');
    likes.className = 'likes';
    likes.append($('thumb').content.cloneNode(true), v.likes?.toLocaleString('en-US') ?? '–');
    row.append(title, views, likes);
    return row;
  }));
}

$('signin').onclick = () => invoke('open_studio');
$('refresh').onclick = () => invoke('refresh');

// Keep the window exactly as tall as its content; long lists stop at the CSS max-height and scroll.
const { getCurrentWindow, LogicalSize } = { ...window.__TAURI__.window, ...window.__TAURI__.dpi };
new ResizeObserver(([entry]) => {
  getCurrentWindow().setSize(new LogicalSize(380, Math.ceil(entry.borderBoxSize[0].blockSize)));
}).observe(document.querySelector('main'));

window.__TAURI__.event.listen('refreshing', () => setRefreshing(true));
window.__TAURI__.event.listen('snapshot', (e) => render(e.payload)).then(() => invoke('snapshot')).then(render);
