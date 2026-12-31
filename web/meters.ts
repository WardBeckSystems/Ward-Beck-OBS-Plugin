/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * Small square VU (Volume Unit) meters for all Console → OBS (Open Broadcaster Software) and OBS → Tap channels (M830C and M830M).
 *
 * - M830C (CONSOLE METERS): one small square VU meter per channel across the console's MASTER, SUB 1–8 and AUX 1–8
 *   buses (matching each flow's live channel count from the Tap), paged 8 channels per width-2 rack module.
 * - M830M (OBS METERS): one small square VU meter per channel across every OBS stream the Tap hears (OBS PROGRAM,
 *   OBS TRACK 1–6, and every OBS <source>), paged 8 channels per width-2 rack module with zero channel cap.
 *
 * Levels come strictly from GET /api/mxl/flow/<id>/levels (via tapBase()) while visible on screen (ShownTimer),
 * animated at 60 fps with square-vu.ts `moveDial`. Offline/silent channels rest cleanly at −∞.
 */

import { racks, type RackFlow } from '../../src/audio/engine/racks';
import { tapBase } from '../../src/core/tap-base';
import { squareVuSvg, moveDial, SQVU_DEFINITIONS } from '../../src/modules/square-vu';
import { ShownTimer, shownFrames } from '../../src/modules/visible-loop';
import { escapeMarkup } from '../../src/core/escape-markup';

/** Reference alignment: −18 dBFS = 0 VU (Ward-Beck / EBU (European Broadcasting Union) standard). */
const ZERO_VU_OFFSET_DB = 18;
/** Channels per width-2 meter bank module (2 columns × 4 rows). */
const CHANNELS_PER_BANK = 8;
/** Poll interval for /api/mxl/flow/<id>/levels while visible on screen. */
const LEVELS_POLL_MS = 100;

export interface MeterChannel {
  flowId: string;
  channel: number;
  label: string;
  title: string;
}

interface FlowLevelsReply {
  flow_id?: string;
  channel_count?: number;
  rms_db?: (number | null)[];
  peak_db?: (number | null)[];
}


/** Ensures the square-VU SVG (Scalable Vector Graphics) gradients (#sqvu-defs and #ir-vu-card / #ir-vu-lamp-bot) exist in the document. */
export function installObsVuDefs(): void {
  if (!document.getElementById('sqvu-defs')) {
    document.body.insertAdjacentHTML('beforeend', SQVU_DEFINITIONS);
  }
  if (!document.getElementById('ir-vu-card')) {
    document.body.insertAdjacentHTML(
      'beforeend',
      `<svg width="0" height="0" style="position:absolute" aria-hidden="true" id="obs-vu-defs"><defs>`
      + `<linearGradient id="ir-vu-card" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#d98a1c"/><stop offset="0.14" stop-color="#f7bd4a"/><stop offset="0.38" stop-color="#ffdc82"/><stop offset="0.72" stop-color="#ffd06a"/><stop offset="0.92" stop-color="#f0a232"/><stop offset="1" stop-color="#b86a10"/></linearGradient>`
      + `<radialGradient id="ir-vu-lamp-bot" cx="0.5" cy="1" r="0.75" gradientTransform="translate(0.5 1) scale(1 0.55) translate(-0.5 -1)"><stop offset="0" stop-color="#fffbe6" stop-opacity="1"/><stop offset="0.22" stop-color="#fff0b8" stop-opacity="0.9"/><stop offset="0.5" stop-color="#ffd36a" stop-opacity="0.45"/><stop offset="0.8" stop-color="#f5a623" stop-opacity="0.12"/><stop offset="1" stop-color="#f5a623" stop-opacity="0"/></radialGradient>`
      + `</defs></svg>`,
    );
  }
}

/** Short channel suffix (L/R for stereo, empty for mono, 1..N for multichannel). */
function channelSuffix(index: number, total: number): string {
  if (total <= 1) return '';
  if (total === 2) return index === 0 ? ' L' : ' R';
  return ` ${index + 1}`;
}

/** Short compact label for a small VU meter cell (fits cleanly under the meter). */
function shortChannelLabel(streamLabel: string, index: number, total: number): string {
  const clean = streamLabel
    .replace(/^OBS\s+/i, '')
    .replace(/^PROGRAM$/i, 'PROG')
    .replace(/^TRACK\s+/i, 'TRK ')
    .trim();
  const suffix = channelSuffix(index, total);
  const maxBase = Math.max(3, 10 - suffix.length);
  return `${clean.slice(0, maxBase).trim()}${suffix}`.toUpperCase();
}

/** All OBS → Tap flows in natural display order: PROGRAM, TRACK 1..6, then OBS sources. */
export function obsFlows(): RackFlow[] {
  const rank = (label: string): [number, string] => {
    const clean = label.replace(/^OBS\s+/i, '').toUpperCase();
    if (clean === 'PROGRAM') return [0, clean];
    if (clean.startsWith('TRACK ')) return [1, clean];
    return [2, clean];
  };
  const seen = new Set<string>();
  return racks.flows
    .filter((flow) => /^OBS\b/i.test(flow.label) && !seen.has(flow.id) && (seen.add(flow.id), true))
    .sort((a, b) => {
      const [ra, na] = rank(a.label), [rb, nb] = rank(b.label);
      return ra !== rb ? ra - rb : na.localeCompare(nb, 'en', { numeric: true });
    });
}

/** Builds the complete list of Console → OBS channels (MASTER L/R, SUB 1..N, AUX 1..N). */
export function consoleMeterChannels(): MeterChannel[] {
  const byId = new Map(racks.flows.map((flow) => [flow.id, flow]));
  const masterCh = Math.max(2, byId.get('wbs-faders-master')?.channels ?? 2);
  const subCh = Math.max(8, byId.get('wbs-faders-sub')?.channels ?? 8);
  const auxCh = Math.max(4, byId.get('wbs-faders-aux')?.channels ?? 8);

  const out: MeterChannel[] = [];
  for (let i = 0; i < masterCh; i++) {
    const suf = channelSuffix(i, masterCh) || ` ${i + 1}`;
    out.push({ flowId: 'wbs-faders-master', channel: i, label: `MST${suf}`, title: `CONSOLE MASTER${suf}` });
  }
  for (let i = 0; i < subCh; i++) {
    out.push({ flowId: 'wbs-faders-sub', channel: i, label: `SUB ${i + 1}`, title: `CONSOLE SUB ${i + 1}` });
  }
  for (let i = 0; i < auxCh; i++) {
    out.push({ flowId: 'wbs-faders-aux', channel: i, label: `AUX ${i + 1}`, title: `CONSOLE AUX ${i + 1}` });
  }
  return out;
}

/** Builds the complete list of OBS → Tap channels across every OBS flow. */
export function obsMeterChannels(): MeterChannel[] {
  const out: MeterChannel[] = [];
  for (const flow of obsFlows()) {
    const count = Math.max(1, flow.channels || 2);
    for (let i = 0; i < count; i++) {
      const suf = channelSuffix(i, count);
      out.push({
        flowId: flow.id,
        channel: i,
        label: shortChannelLabel(flow.label, i, count),
        title: `${flow.label}${suf}`,
      });
    }
  }
  return out;
}

/** Renders one or more width-2 rack modules holding small square VU meters (8 per module). */
function renderBankModules(
  channels: MeterChannel[],
  opts: { model: string; card: string; groupTitle: string; foot: string; emptyLabel: string; idle: boolean },
): string {
  if (!channels.length) {
    return `<section class="wbs-mod obs-mod obs-meters${opts.idle ? ' ir-idle' : ''}" data-rack-units="2" style="--rack-units:2" data-card="${escapeMarkup(opts.card)}" aria-label="${escapeMarkup(`${opts.model} ${opts.card}`)}">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>${escapeMarkup(opts.model)}</span></div>
      <div class="wbs-mod-grp" data-title="${escapeMarkup(opts.groupTitle)}">
        <div class="obs-vu-empty">${escapeMarkup(opts.emptyLabel)}</div>
      </div>
      <div class="wbs-mod-does">${escapeMarkup(opts.foot)}</div>
    </section>`;
  }

  const bankCount = Math.ceil(channels.length / CHANNELS_PER_BANK);
  const html: string[] = [];
  for (let bank = 0; bank < bankCount; bank++) {
    const slice = channels.slice(bank * CHANNELS_PER_BANK, (bank + 1) * CHANNELS_PER_BANK);
    const title = bankCount > 1 ? `${opts.groupTitle} ${bank + 1}/${bankCount}` : opts.groupTitle;
    const cells = slice
      .map(
        (ch) => `<div class="obs-vu-cell" data-obs-vu-flow="${escapeMarkup(ch.flowId)}" data-obs-vu-ch="${ch.channel}" title="${escapeMarkup(ch.title)}">`
          + `<div class="obs-vu-dial">${squareVuSvg(undefined, 'crop')}</div>`
          + `<span class="obs-vu-lbl">${escapeMarkup(ch.label)}</span>`
          + `</div>`,
      )
      .join('');
    html.push(
      `<section class="wbs-mod obs-mod obs-meters${opts.idle ? ' ir-idle' : ''}" data-rack-units="2" style="--rack-units:2" data-card="${escapeMarkup(opts.card)}" aria-label="${escapeMarkup(`${opts.model} ${opts.card} ${bank + 1}`)}">`
      + `<div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>${escapeMarkup(opts.model)}</span></div>`
      + `<div class="wbs-mod-grp" data-title="${escapeMarkup(title)}"><div class="obs-vu-grid">${cells}</div></div>`
      + `<div class="wbs-mod-does">${escapeMarkup(opts.foot)}</div>`
      + `</section>`,
    );
  }
  return html.join('');
}

/** Renders all M830C (Console → OBS) and M830M (OBS → Tap) small square VU meter modules. */
export function renderObsMeterModules(): { html: string; flowIds: string[] } {
  const consoleChs = consoleMeterChannels();
  const obsChs = obsMeterChannels();
  const flowIds = [...new Set([...consoleChs, ...obsChs].map((ch) => ch.flowId))];

  const consoleHtml = renderBankModules(consoleChs, {
    model: 'M830C',
    card: 'Console OBS Meters',
    groupTitle: 'CONSOLE › OBS',
    foot: 'CONSOLE VU',
    emptyLabel: 'NO TAP',
    idle: !racks.online,
  });

  const obsHtml = renderBankModules(obsChs, {
    model: 'M830M',
    card: 'OBS Channel Meters',
    groupTitle: 'OBS › TAP',
    foot: 'OBS VU',
    emptyLabel: racks.online ? 'NO OBS STREAMS' : 'NO TAP',
    idle: !racks.online || obsChs.length === 0,
  });

  return { html: consoleHtml + obsHtml, flowIds };
}

/** Polls /api/mxl/flow/<id>/levels while `element` is on screen and animates every `[data-obs-vu-flow]` needle. */
export class ObsChannelMeterPoller {
  private levels = new Map<string, number[]>();
  private flowIds: string[] = [];
  private busy = false;
  private timer: ShownTimer;
  private stopWatch: () => void;
  private stopFrames: () => void;

  constructor(private element: HTMLElement) {
    this.timer = new ShownTimer(LEVELS_POLL_MS, () => void this.poll());
    this.stopWatch = this.timer.watch(element);
    this.stopFrames = shownFrames(element, () => this.paint());
  }

  /** Updates the set of flow IDs currently rendered in the OBS tab. */
  setFlows(ids: string[]): void {
    this.flowIds = ids;
  }

  private async poll(): Promise<void> {
    if (this.busy || !this.flowIds.length) return;
    this.busy = true;
    const base = tapBase();
    const ids = [...this.flowIds];
    try {
      await Promise.all(
        ids.map(async (id) => {
          try {
            const response = await fetch(`${base}/api/mxl/flow/${encodeURIComponent(id)}/levels`, { cache: 'no-store' });
            if (!response.ok) return;
            const reply = (await response.json()) as FlowLevelsReply;
            const source = Array.isArray(reply.rms_db) && reply.rms_db.length ? reply.rms_db : reply.peak_db;
            if (Array.isArray(source)) {
              this.levels.set(
                id,
                source.map((val) => (typeof val === 'number' && Number.isFinite(val) ? val : -120)),
              );
            }
          } catch {
            // Leave offline/unreachable flows resting cleanly.
          }
        }),
      );
    } finally {
      this.busy = false;
    }
  }

  private paint(): void {
    const online = racks.online;
    this.element.querySelectorAll<HTMLElement>('[data-obs-vu-flow]').forEach((cell) => {
      const flowId = cell.dataset.obsVuFlow!;
      const ch = Number(cell.dataset.obsVuCh ?? 0);
      const dbfs = online ? (this.levels.get(flowId)?.[ch] ?? -120) : -120;
      const needle = cell.querySelector('.ir-vusq-needle');
      if (needle) moveDial(needle, dbfs > -90 ? dbfs + ZERO_VU_OFFSET_DB : -120);
    });
  }

  stop(): void {
    this.stopWatch();
    this.stopFrames();
  }
}
