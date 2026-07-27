import {axes} from './axes.ts';
import {determinismFixtures} from './fixtures.ts';
import {reconcile} from './inventory.ts';
import type {ObservedDivergence} from './inventory.ts';
import {naplBin, runOperation} from './harness.ts';

function toLines(text: string): number {
  if (text === '') return 0;
  return text.replace(/\n$/, '').split('\n').length;
}

function main(): void {
  const fixtures = determinismFixtures();
  const observed: ObservedDivergence[] = [];
  const baselineFailures: string[] = [];
  const started = Date.now();

  process.stdout.write(`determinism matrix over ${fixtures.length} fixtures x ${axes.length} axes\n`);
  process.stdout.write(`binary: ${naplBin()}\n\n`);

  for (const fixture of fixtures) {
    const baseline = runOperation(fixture);
    if (baseline.exitCode !== fixture.expect.exitCode) {
      baselineFailures.push(
        `${fixture.name}: baseline exit ${baseline.exitCode} != expected ${fixture.expect.exitCode}\n${baseline.stdout}${baseline.stderr}`,
      );
    }
    process.stdout.write(`${fixture.name}  (baseline exit ${baseline.exitCode}, ${toLines(baseline.stdout)} stdout line(s))\n`);
    for (const axis of axes) {
      const divergences = axis.compare(fixture, baseline);
      if (divergences.length === 0) {
        process.stdout.write(`  ok      ${axis.name}: ${axis.summary}\n`);
      } else {
        observed.push({fixture: fixture.name, axis: axis.name});
        for (const divergence of divergences) {
          process.stdout.write(`  DIVERGE ${axis.name} [${divergence.stream}]\n${divergence.detail}\n`);
        }
      }
    }
    process.stdout.write('\n');
  }

  const {unexpected, stale} = reconcile(observed);
  const totalMs = Date.now() - started;

  process.stdout.write(`observed divergences: ${observed.length}; unexpected: ${unexpected.length}; stale inventory: ${stale.length}\n`);
  for (const item of unexpected) {
    process.stdout.write(`  UNEXPECTED nondeterminism: ${item.fixture} / ${item.axis} (not in the frozen inventory)\n`);
  }
  for (const entry of stale) {
    process.stdout.write(`  STALE inventory entry: ${entry.fixture} / ${entry.axis} no longer diverges, remove it\n`);
  }
  for (const failure of baselineFailures) {
    process.stdout.write(`  BASELINE broken: ${failure}\n`);
  }

  const ok = unexpected.length === 0 && stale.length === 0 && baselineFailures.length === 0;
  process.stdout.write(`\n${ok ? 'PASS' : 'FAIL'}  determinism suite  (${totalMs}ms)\n`);
  if (!ok) process.exitCode = 1;
}

main();
