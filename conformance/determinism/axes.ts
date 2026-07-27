import {compareRuns, runOperation} from './harness.ts';
import type {Divergence, RunOutput} from './harness.ts';
import type {Scenario} from '../runner/types.ts';

export interface Axis {
  name: string;
  summary: string;
  compare(scenario: Scenario, baseline: RunOutput): Divergence[];
}

const LOCALE = 'fr_FR.UTF-8';

export const axes: Axis[] = [
  {
    name: 'repeat',
    summary: 'a second run in a fresh working tree under a fresh process id',
    compare(scenario, baseline) {
      return compareRuns(baseline, runOperation(scenario));
    },
  },
  {
    name: 'locale',
    summary: 'a non-C locale across every LC category',
    compare(scenario, baseline) {
      const variant = runOperation(scenario, {
        envSet: {
          LANG: LOCALE,
          LC_ALL: LOCALE,
          LC_CTYPE: LOCALE,
          LC_NUMERIC: LOCALE,
          LC_TIME: LOCALE,
          LC_COLLATE: LOCALE,
        },
      });
      return compareRuns(baseline, variant);
    },
  },
  {
    name: 'timezone',
    summary: 'a half-hour-offset timezone',
    compare(scenario, baseline) {
      return compareRuns(baseline, runOperation(scenario, {envSet: {TZ: 'Asia/Kolkata'}}));
    },
  },
  {
    name: 'clock',
    summary: 'a different pinned fixed clock value',
    compare(scenario, baseline) {
      return compareRuns(baseline, runOperation(scenario, {envSet: {NAPL_FIXED_NOW: '2019-11-05T13:37:42.123Z'}}));
    },
  },
  {
    name: 'clock-unpinned',
    summary: 'two wall-clock runs with the fixed clock removed',
    compare(scenario) {
      const first = runOperation(scenario, {envUnset: ['NAPL_FIXED_NOW']});
      const second = runOperation(scenario, {envUnset: ['NAPL_FIXED_NOW']});
      return compareRuns(first, second);
    },
  },
  {
    name: 'shuffle',
    summary: 'reversed on-disk creation order of every written file',
    compare(scenario, baseline) {
      return compareRuns(baseline, runOperation(scenario, {reverseWriteOrder: true}));
    },
  },
];
