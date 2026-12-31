# youtube-stats

macOS menu bar app: your exact YouTube subscriber count in the menu bar, your videos' views and likes on click. Refreshes every minute.

![The popover in dark and light mode, with subscribers, views and likes](docs/popover.png)

<details>
<summary>First run and refreshing</summary>

![The sign-in prompt, and the popover while it refreshes](docs/states.png)

</details>

Screenshots show sample data.

- Left-click: popover with your videos. Right-click: refresh, switch channel or sign out, quit.
- Works with menu bar managers such as Thaw: the item keeps one fixed name, so it stays where you put it.
- First run: click the icon, then **Sign in to YouTube**.

## Install

Needs macOS 14 or later, Apple Silicon or Intel.

1. Download the `.dmg` from the [latest release](../../releases/latest) and drag **youtube-stats** to Applications.
2. The app isn't notarized by Apple, so macOS blocks the first launch. Open it once, then go to System Settings → Privacy & Security and click **Open Anyway**.

## Build

Needs Rust and Node.

```bash
npm install
npm test
npm run build
```

The app lands in `src-tauri/target/release/bundle/macos/`. Copy it to Applications and open it there; macOS 27 can misplace menu bar items of apps run from a build folder.

## How it works

YouTube's public API rounds subscriber counts above 1,000, so a hidden window stays signed in to YouTube Studio and `src-tauri/src/studio.js` asks Studio's own endpoints for the exact numbers. Both come from Studio's analytics (lifetime totals), so views match Insights, not the lagging public counter in Studio's Content tab. Those endpoints are undocumented: if the count stops updating, that file is the place to look. Your sign-in stays in the app's local web storage.

## Release

Set the new version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, commit, then push a matching tag:

```bash
git tag v1.0.1
git push origin main v1.0.1
```

The [release workflow](.github/workflows/release.yml) tests, builds a universal `.dmg` and publishes it.

Not affiliated with YouTube or Google.
