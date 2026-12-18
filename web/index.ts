/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The OBS bucket (the footer's OBS drop-up, between NMOS and CONTROL; user, 2026-12-17: "OBS needs its own drop up",
 * "a module that presents the OBS downloader to tie the console into OBS", "right of nmos", "to the left of control").
 *
 *   M830   OBS PLUGIN (3)  the plugin's release (its version from GitHub), DOWNLOAD for this computer, the four steps
 *   M830L  OBS LINK (2)    CONSOLE → OBS: what the WBS TAP source offers; OBS → TAP: the OBS streams the Tap hears now,
 *                          green (the lamp is lit while any is there)
 *
 * The plugin itself is this repo (plugin/, core/): see README.md. Used by: the XTM's src/app.ts (ObsView).
 */

import { patchRack } from '../../src/modules/rack-patch';
import { racks } from '../../src/audio/engine/racks';
import { dotName } from '../../src/views/xtm/lib/dot-name';

const REPO = 'https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin';
const API = 'https://api.github.com/repos/WardBeckSystems/Ward-Beck-OBS-Plugin/releases/latest';
/** The release file for each system there is one for (Linux only, 2026-12-17). */
const FILES: Record<string, string> = { LINUX: 'wbs-tap-obs-linux-x86_64.tar.gz' };
/** What the WBS TAP source offers in OBS (README: MASTER, SUB 1-8, AUX 1-4). */
const OFFERS = ['MASTER', 'SUB 1-8', 'AUX 1-4', 'ALL STREAMS'];
const LINK_ROWS = 6;

const esc = (v: unknown): string => String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));

/** This computer's system, as the release files name it ('' a phone or tablet). */
function osName(): string {
  const s = `${(navigator as { userAgentData?: { platform?: string } }).userAgentData?.platform ?? navigator.platform ?? ''} ${navigator.userAgent}`;
  if (/Android|iPhone|iPad|iPod/i.test(s)) return '';
  if (/Win/i.test(s)) return 'WINDOWS';
  if (/Mac/i.test(s)) return 'macOS';
  return /Linux|X11|CrOS/i.test(s) ? 'LINUX' : '';
}

/** The latest release's tag, asked of GitHub once a session. Why: the face shows what DOWNLOAD gives. */
let version = sessionStorage.getItem('wbs-obs-version') || '';
let asked = false;
function askVersion(then: () => void): void {
  if (asked || version) return;
  asked = true;
  fetch(API, { headers: { Accept: 'application/vnd.github+json' } })
    .then((r) => (r.ok ? r.json() : null))
    .then((j: { tag_name?: string } | null) => {
      if (!j?.tag_name) return;
      version = j.tag_name.toUpperCase();
      sessionStorage.setItem('wbs-obs-version', version);
      then();
    })
    .catch(() => { /* offline: the face says RELEASES */ });
}

export class ObsView {
  constructor(private el: HTMLElement) {}

  /** Draws the bucket and follows the Tap's streams. Why: the XTM calls it once. */
  build(): this {
    this.el.dataset.rackAlign = 'centre';
    racks.onChange(() => this.render());
    racks.watch(this.el);
    this.render();
    askVersion(() => this.render());
    return this;
  }

  /** The OBS streams the Tap hears now (named OBS PROGRAM, OBS TRACK 1 … , OBS <source>). */
  private streams(): string[] {
    return [...new Set(racks.flows.map((f) => f.label).filter((l) => /^OBS\b/i.test(l)))].sort();
  }

  private render(): void {
    const os = osName(), file = FILES[os];
    const href = file ? `${REPO}/releases/latest/download/${file}` : `${REPO}/releases/latest`;
    const key = file ? `DOWNLOAD FOR ${os}` : os ? `${os}: NOT YET` : 'RELEASES';
    const tip = file ? `Download ${file}, the plugin for ${os}` : `There is no plugin for ${os || 'this device'} yet: the releases`;
    const steps = ['UNPACK IT', 'RUN ./install.sh', 'START OBS AGAIN', 'SOURCES ▸ + ▸ WBS TAP'];
    const plugin = `<section class="wbs-mod obs-mod obs-plugin" data-rack-units="3" style="--rack-units:3" data-card="OBS Plugin" aria-label="M830 OBS plugin download">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M830</span></div>
      <div class="wbs-mod-grp" data-title="WBS TAP FOR OBS">${dotName(version || 'RELEASES', 12, 'obs-ver', version ? 'green' : 'red')}</div>
      <a class="wbs-key obs-get" href="${esc(href)}" target="_blank" rel="noopener" title="${esc(tip)}">${esc(key)}</a>
      <p class="obs-also" title="The Tap's installer puts the plugin into OBS when OBS is there (line obs; bash install.sh --with obs when OBS comes later)">ALSO IN THE TAP'S INSTALLER</p>
      <ol class="obs-steps">${steps.map((s) => `<li>${esc(s)}</li>`).join('')}</ol>
      <a class="wbs-key obs-readme" href="${REPO}#readme" target="_blank" rel="noopener" title="How it works, how to build it">README</a>
      <div class="wbs-mod-does">OBS Plugin</div>
    </section>`;
    const seen = this.streams();
    const rows = Array.from({ length: LINK_ROWS }, (_, i) => {
      const s = seen[i];
      if (i === LINK_ROWS - 1 && seen.length > LINK_ROWS) return dotName(`+${seen.length - i} MORE`, 12, '', 'green');
      return dotName(s ? s.replace(/^OBS\s+/i, '') : i === 0 ? 'NO OBS' : ' ', 12, '', s ? 'green' : 'red');
    }).join('');
    const link = `<section class="wbs-mod obs-mod obs-link" data-rack-units="2" style="--rack-units:2" data-card="OBS Link" aria-label="M830L OBS link">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M830L</span></div>
      <div class="wbs-mod-grp" data-title="CONSOLE › OBS">${OFFERS.map((o) => dotName(o, 12, '', 'red')).join('')}</div>
      <div class="wbs-mod-grp" data-title="OBS › TAP"><i class="obs-lamp${seen.length ? ' lit' : ''}" title="${seen.length ? `${seen.length} OBS streams in the Tap` : 'No OBS streams: start OBS with the plugin'}"></i>${rows}</div>
      <div class="wbs-mod-does">OBS Link</div>
    </section>`;
    patchRack(this.el, `<div class="wbs-bay obs-bay">${plugin}${link}</div>`);
  }
}
