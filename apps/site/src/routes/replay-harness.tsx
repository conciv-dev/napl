import {createFileRoute} from '@tanstack/react-router'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {replayPreview} from '@/lib/replay-preview'
import {ReplayPlayground} from '@/components/replay/replay-playground'

export const Route = createFileRoute('/replay-harness')({
  component: ReplayHarness,
})

function ReplayHarness() {
  return (
    <HomeLayout {...baseOptions()}>
      <main className="mx-auto flex w-full max-w-[900px] flex-col gap-4 px-4 py-8 lg:px-8">
        <header className="flex flex-col gap-1">
          <div className="text-[11px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
            Replay engine preview
          </div>
          <h1 className="text-2xl font-bold tracking-tight">A recorded state graph you can drive</h1>
          <p className="text-sm text-fd-muted-foreground">
            Every command below plays a run that a real toolchain recorded from this exact workspace state. Fix the
            prompt and run again to walk the recorded path. Move the workspace somewhere the recording never went and
            the engine says so instead of inventing a reply.
          </p>
        </header>
        <ReplayPlayground
          fixture={replayPreview.fixture}
          checks={replayPreview.checks}
          regions={replayPreview.regions}
          objective="Run the flagged gen, fix the prompt, then run the clean gen"
        />
      </main>
    </HomeLayout>
  )
}
