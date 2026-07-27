import {describe, expect, it} from 'vitest';
import {axes} from './axes.ts';
import {determinismFixtures} from './fixtures.ts';
import {characterizedRuntimeIdentitySurfaces, knownNondeterminism, reconcile} from './inventory.ts';
import {compareRuns, runOperation} from './harness.ts';

describe('determinism fixtures', () => {
  it('resolves every named fixture from the corpus', () => {
    const fixtures = determinismFixtures();
    expect(fixtures.length).toBe(8);
    for (const fixture of fixtures) {
      expect(typeof fixture.expect.exitCode).toBe('number');
    }
  });

  it('exposes the six environment axes', () => {
    expect(axes.map((axis) => axis.name)).toEqual(['repeat', 'locale', 'timezone', 'clock', 'clock-unpinned', 'shuffle']);
  });
});

describe('known-nondeterminism inventory', () => {
  it('is frozen empty for observable output today', () => {
    expect(knownNondeterminism).toEqual([]);
  });

  it('reconciles an all-invariant run to no unexpected and no stale entries', () => {
    const {unexpected, stale} = reconcile([]);
    expect(unexpected).toEqual([]);
    expect(stale).toEqual([]);
  });

  it('flags an unlisted observed divergence as unexpected', () => {
    const {unexpected} = reconcile([{fixture: 'status-clean', axis: 'locale'}]);
    expect(unexpected.length).toBe(1);
  });

  it('records the non-observable runtime-identity surfaces', () => {
    expect(characterizedRuntimeIdentitySurfaces.length).toBeGreaterThan(0);
    for (const surface of characterizedRuntimeIdentitySurfaces) {
      expect(surface.operation).not.toBe('');
      expect(surface.divergence).not.toBe('');
    }
  });
});

describe('determinism harness wiring', () => {
  it('runs a fast fixture invariant across the locale axis', () => {
    const fixture = determinismFixtures().find((scenario) => scenario.name === 'duplicate-module');
    expect(fixture).toBeDefined();
    if (fixture === undefined) return;
    const baseline = runOperation(fixture);
    expect(baseline.exitCode).toBe(fixture.expect.exitCode);
    const variant = runOperation(fixture, {envSet: {LANG: 'fr_FR.UTF-8', LC_ALL: 'fr_FR.UTF-8'}});
    expect(compareRuns(baseline, variant)).toEqual([]);
  });
});
