/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The OBS (Open Broadcaster Software) bucket (the footer's OBS drop-up, between NMOS (Networked Media Open Specifications) and `CONTROL`; user, 2026-12-17: "OBS needs its own drop up",
 * "a module that presents the OBS downloader to tie the console into OBS", "right of nmos", "to the left of control").
 *
 *   M830   OBS PLUGIN (3)        the plugin's release (its version from GitHub), DOWNLOAD for this computer, the steps
 *   M830L  OBS LINK (2)          CONSOLE → OBS: what the `Ward-Beck Audio Tap` source offers; OBS → TAP: the OBS streams the Tap
 *                                hears now, green (the lamp is lit while any is there)
 *   M830C  CONSOLE OBS METERS    small square VU (Volume Unit) meters for every console bus channel sent to OBS (MASTER,
 *                                SUB 1-8, the auxiliary buses 1-8)
 *   M830M  OBS CHANNEL METERS    small square VU meters for every channel of every OBS stream in the Tap
 *   M830T, M830K, M830S          the graphics of the TIMING rack, a module each: COUNTER, CLOCK, SCOREBOARD (user,
 *                                2026-12-21). Their faces are the Timer's (Timer.WBSps.ca/web/obs-bridge.ts): the
 *                                shell (src/app.ts) draws them into the bay that build() leaves for them (graphicBay).
 *
 * The plugin itself is this repository (plugin/, core/): see README.md. Used by: the XTM (Ward-Beck XTM console)'s src/app.ts (ObsView).
 */

import { patchRack } from '../../src/modules/rack-patch';
import { racks } from '../../src/audio/engine/racks';
import { dotName } from '../../src/views/xtm/lib/dot-name';
import {
  ObsChannelMeterPoller,
  installObsVuDefs,
  obsFlows,
  renderObsMeterModules,
} from './meters';

const REPOSITORY_URL = 'https://github.com/WardBeckSystems/Ward-Beck-OBS-Plugin';
const API = 'https://api.github.com/repos/WardBeckSystems/Ward-Beck-OBS-Plugin/releases/latest';
/** The release file for each system there is one for (Linux only, 2026-12-17). */
const FILES: Record<string, string> = { LINUX: 'wbs-tap-obs-linux-x86_64.tar.gz' };
/** What the `Ward-Beck Audio Tap` source offers in OBS (README: `MASTER`, `SUB 1-8`, `AUX 1-8`, `XTM-4 VU`). */
const OFFERS = ['MASTER', 'SUB 1-8', 'AUX 1-8', 'XTM-4 VU'];
const LINK_ROWS = 6;

const escapeHtml = (value: unknown): string => String(value ?? '').replace(/[&<>"]/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[character]!));

/** This computer's system, as the release files name it ('' a phone or tablet). */
function osName(): string {
  const systemText = `${(navigator as { userAgentData?: { platform?: string } }).userAgentData?.platform ?? navigator.platform ?? ''} ${navigator.userAgent}`;
  if (/Android|iPhone|iPad|iPod/i.test(systemText)) return '';
  if (/Win/i.test(systemText)) return 'WINDOWS';
  if (/Mac/i.test(systemText)) return 'macOS';
  return /Linux|X11|CrOS/i.test(systemText) ? 'LINUX' : '';
}

/** The latest release's tag, asked of GitHub once a session. Why: the face shows what DOWNLOAD gives. */
let version = sessionStorage.getItem('wbs-obs-version') || '';
let asked = false;
function askVersion(then: () => void): void {
  if (asked || version) return;
  asked = true;
  fetch(API, { headers: { Accept: 'application/vnd.github+json' } })
    .then((reply) => (reply.ok ? reply.json() : null))
    .then((release: { tag_name?: string } | null) => {
      if (!release?.tag_name) return;
      version = release.tag_name.toUpperCase();
      sessionStorage.setItem('wbs-obs-version', version);
      then();
    })
    .catch(() => { /* offline: the face says RELEASES */ });
}

export class ObsView {
  private poller: ObsChannelMeterPoller | null = null;
  /** Where render() draws the bucket's own modules. Why: the M830S OBS GRAPHIC keeps a bay of its own that render() leaves alone. */
  private host!: HTMLElement;
  /** The bay of the M830S OBS GRAPHIC, first in the bucket. Why: the shell draws the Timer's face into it (a module repository imports no other). */
  graphicBay!: HTMLElement;

  constructor(private element: HTMLElement) {}

  /** Draws the bucket and follows the Tap's streams + per-channel VU meters. Why: the XTM calls it once. */
  build(): this {
    this.element.dataset.rackAlign = 'centre';
    // the OBS GRAPHIC first: the graphic for OBS shows on the bucket's first tab
    this.element.innerHTML = '<div class="wbs-bay obs-graphic-bay"></div><div class="obs-host"></div>';
    this.host = this.element.querySelector<HTMLElement>('.obs-host')!;
    this.graphicBay = this.element.querySelector<HTMLElement>('.obs-graphic-bay')!;
    this.poller = new ObsChannelMeterPoller(this.element);
    racks.onChange(() => this.render());
    racks.watch(this.element);
    this.render();
    askVersion(() => this.render());
    return this;
  }

  private render(): void {
    installObsVuDefs();
    const os = osName(), file = FILES[os];
    const href = file ? `${REPOSITORY_URL}/releases/latest/download/${file}` : `${REPOSITORY_URL}/releases/latest`;
    const key = file ? `DOWNLOAD FOR ${os}` : os ? `${os}: NOT YET` : 'RELEASES';
    const tip = file ? `Download ${file}, the plugin for ${os}` : `There is no plugin for ${os || 'this device'} yet: the releases`;
    const steps = ['UNPACK IT', 'RUN ./install.sh', 'START OBS AGAIN', 'SOURCES ▸ + ▸ WARD-BECK AUDIO TAP', 'SOURCES ▸ + ▸ WARD-BECK METERS'];
    const plugin = `<section class="wbs-mod obs-mod obs-plugin" data-rack-units="3" style="--rack-units:3" data-card="OBS Plugin" aria-label="M830 OBS plugin download">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M830</span></div>
      <div class="wbs-mod-grp" data-title="WARD-BECK AUDIO TAP FOR OBS">${dotName(version || 'RELEASES', 12, 'obs-ver', version ? 'green' : 'red')}</div>
      <a class="wbs-key obs-get" href="${escapeHtml(href)}" target="_blank" rel="noopener" title="${escapeHtml(tip)}">${escapeHtml(key)}</a>
      <p class="obs-also" title="The Tap's installer puts the plugin into OBS when OBS is there (line obs; bash install.sh --with obs when OBS comes later)">ALSO IN THE TAP'S INSTALLER</p>
      <ol class="obs-steps">${steps.map((step) => `<li>${escapeHtml(step)}</li>`).join('')}</ol>
      <a class="wbs-key obs-readme" href="${REPOSITORY_URL}#readme" target="_blank" rel="noopener" title="How it works, how to build it">README</a>
      <div class="wbs-mod-does">OBS Plugin</div>
    </section>`;
    const seen = obsFlows().map((flow) => flow.label);
    const rows = Array.from({ length: LINK_ROWS }, (_, rowIndex) => {
      const stream = seen[rowIndex];
      if (rowIndex === LINK_ROWS - 1 && seen.length > LINK_ROWS) return dotName(`+${seen.length - rowIndex} MORE`, 12, '', 'green');
      return dotName(stream ? stream.replace(/^OBS\s+/i, '') : rowIndex === 0 ? 'NO OBS' : ' ', 12, '', stream ? 'green' : 'red');
    }).join('');
    const link = `<section class="wbs-mod obs-mod obs-link" data-rack-units="2" style="--rack-units:2" data-card="OBS Link" aria-label="M830L OBS link">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>M830L</span></div>
      <div class="wbs-mod-grp" data-title="CONSOLE › OBS">${OFFERS.map((offer) => dotName(offer, 12, '', 'red')).join('')}</div>
      <div class="wbs-mod-grp" data-title="OBS › TAP"><i class="obs-lamp${seen.length ? ' lit' : ''}" title="${seen.length ? `${seen.length} OBS streams in the Tap` : 'No OBS streams: start OBS with the plugin'}"></i>${rows}</div>
      <div class="wbs-mod-does">OBS Link</div>
    </section>`;
    const { html: meterModules, flowIds } = renderObsMeterModules();
    this.poller?.setFlows(flowIds);
    patchRack(this.host, `<div class="wbs-bay obs-bay">${plugin}${link}${meterModules}</div>`);
  }
}

export { ObsChannelMeterPoller, installObsVuDefs, renderObsMeterModules } from './meters';
