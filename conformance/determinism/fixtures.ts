import {loadScenario} from '../runner/load.ts';
import {scenarioFiles} from '../runner/run-all.ts';
import type {Scenario} from '../runner/types.ts';

const FIXTURE_NAMES = [
  'status-clean',
  'status-prompt-stale-never',
  'status-prompt-stale-changed',
  'status-drift',
  'status-unattributed',
  'duplicate-module',
  'status-discovery-order',
  'status-env-invariant',
];

export function determinismFixtures(): Scenario[] {
  const byName = new Map<string, Scenario>();
  for (const path of scenarioFiles()) {
    const scenario = loadScenario(path);
    byName.set(scenario.name, scenario);
  }
  return FIXTURE_NAMES.map((name) => {
    const scenario = byName.get(name);
    if (scenario === undefined) throw new Error(`determinism fixture references unknown scenario "${name}"`);
    return scenario;
  });
}
