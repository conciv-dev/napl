import {spawnSync} from 'node:child_process';
import {chmodSync, existsSync, mkdirSync, mkdtempSync, realpathSync, renameSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {delimiter, dirname, join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {applyTemplate, normalizePaths} from '../runner/template.ts';
import type {PreludeStep, Scenario} from '../runner/types.ts';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = join(HERE, '..', '..');
const FAKE_BIN = join(REPO_ROOT, 'conformance', 'fake-claude');
const DEFAULT_BIN = join(REPO_ROOT, 'rust', 'target', 'release', 'napl');
const DEFAULT_NOW = '2026-07-23T00:00:00.000Z';

export interface RunOutput {
  exitCode: number;
  stdout: string;
  stderr: string;
}

export interface RunOptions {
  envSet?: Record<string, string>;
  envUnset?: string[];
  reverseWriteOrder?: boolean;
}

export function naplBin(): string {
  const override = process.env.NAPL_BIN;
  return override !== undefined && override !== '' ? override : DEFAULT_BIN;
}

function orderedEntries<T>(record: Record<string, T>, reverse: boolean): [string, T][] {
  const entries = Object.entries(record);
  return reverse ? entries.reverse() : entries;
}

function writeFiles(base: string, files: Record<string, string>, cwd: string, runnerPid: number, reverse: boolean): void {
  for (const [rel, rawContent] of orderedEntries(files, reverse)) {
    const abs = join(base, rel);
    mkdirSync(dirname(abs), {recursive: true});
    if (existsSync(abs)) chmodSync(abs, 0o644);
    writeFileSync(abs, applyTemplate(rawContent, {cwd, runnerPid}), 'utf8');
  }
}

function baseEnv(realWork: string, runnerPid: number, scriptPath: string, statePath: string, captureDir: string, scenario: Scenario, options: RunOptions): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = {
    ...process.env,
    PATH: `${FAKE_BIN}${delimiter}${process.env.PATH ?? ''}`,
    NAPL_FIXED_NOW: DEFAULT_NOW,
    NAPL_FAKE_CLAUDE_SCRIPT: scriptPath,
    NAPL_FAKE_CLAUDE_STATE: statePath,
    NAPL_FAKE_CLAUDE_CAPTURE: captureDir,
    NAPL_FAKE_TEST_EXIT: String(scenario.testExit ?? 0),
    NAPL_FAKE_TEST_OUTPUT: scenario.testOutput ?? '',
  };
  for (const [key, value] of Object.entries(scenario.env ?? {})) {
    env[key] = applyTemplate(value, {cwd: realWork, runnerPid});
  }
  for (const [key, value] of Object.entries(options.envSet ?? {})) {
    env[key] = applyTemplate(value, {cwd: realWork, runnerPid});
  }
  for (const key of options.envUnset ?? []) {
    delete env[key];
  }
  return env;
}

function runPrelude(realWork: string, harness: string, prelude: PreludeStep[], runnerPid: number, options: RunOptions): void {
  const command = naplBin();
  prelude.forEach((step, index) => {
    if (step.files !== undefined) writeFiles(realWork, step.files, realWork, runnerPid, options.reverseWriteOrder === true);
    for (const rel of step.remove ?? []) {
      rmSync(join(realWork, rel), {recursive: true, force: true});
    }
    for (const [from, to] of Object.entries(step.move ?? {})) {
      const dest = join(realWork, to);
      mkdirSync(dirname(dest), {recursive: true});
      renameSync(join(realWork, from), dest);
    }
    if (step.run !== undefined) {
      const scriptPath = join(harness, `prelude-${index}-script.json`);
      writeFileSync(scriptPath, JSON.stringify(step.script ?? {}), 'utf8');
      const statePath = join(harness, `prelude-${index}-state.json`);
      const captureDir = join(harness, `prelude-${index}-capture`);
      mkdirSync(captureDir, {recursive: true});
      const stepScenario: Scenario = {...(step as unknown as Scenario), env: step.env};
      const env = baseEnv(realWork, runnerPid, scriptPath, statePath, captureDir, stepScenario, options);
      spawnSync(command, step.run, {cwd: realWork, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']});
    }
  });
}

export function runOperation(scenario: Scenario, options: RunOptions = {}): RunOutput {
  const workdir = mkdtempSync(join(tmpdir(), 'napl-det-'));
  const realWork = realpathSync(workdir);
  const harness = mkdtempSync(join(tmpdir(), 'napl-det-harness-'));
  const runnerPid = process.pid;
  try {
    if (scenario.setup !== undefined) writeFiles(realWork, scenario.setup, realWork, runnerPid, options.reverseWriteOrder === true);
    if (scenario.prelude !== undefined) runPrelude(realWork, harness, scenario.prelude, runnerPid, options);

    const scriptPath = join(harness, 'script.json');
    writeFileSync(scriptPath, JSON.stringify(scenario.script ?? {}), 'utf8');
    const statePath = join(harness, 'state.json');
    const captureDir = join(harness, 'capture');
    mkdirSync(captureDir, {recursive: true});
    const env = baseEnv(realWork, runnerPid, scriptPath, statePath, captureDir, scenario, options);
    const proc = spawnSync(naplBin(), scenario.run, {cwd: realWork, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']});
    return {
      exitCode: proc.status ?? 0,
      stdout: normalizePaths(proc.stdout ?? '', workdir, realWork),
      stderr: normalizePaths(proc.stderr ?? '', workdir, realWork),
    };
  } finally {
    rmSync(workdir, {recursive: true, force: true});
    rmSync(harness, {recursive: true, force: true});
  }
}

export interface Divergence {
  stream: string;
  detail: string;
}

export function compareRuns(reference: RunOutput, variant: RunOutput): Divergence[] {
  const out: Divergence[] = [];
  if (reference.exitCode !== variant.exitCode) {
    out.push({stream: 'exitCode', detail: `reference ${reference.exitCode}, variant ${variant.exitCode}`});
  }
  if (reference.stdout !== variant.stdout) {
    out.push({stream: 'stdout', detail: `reference:\n${reference.stdout}\nvariant:\n${variant.stdout}`});
  }
  if (reference.stderr !== variant.stderr) {
    out.push({stream: 'stderr', detail: `reference:\n${reference.stderr}\nvariant:\n${variant.stderr}`});
  }
  return out;
}
