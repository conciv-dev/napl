// @vitest-environment jsdom
import {afterEach, describe, expect, it, vi} from 'vitest'
import {act, cleanup, renderHook} from '@testing-library/react'
import {useDebouncedCallback} from '@tanstack/react-pacer'
import {commitDraftWrite} from '../src/lib/lesson-draft/controller-core'

afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

describe('lesson draft controller teardown', () => {
  it('cancels a pending ownership-checked write when the route tears down', () => {
    vi.useFakeTimers()
    const navigate = vi.fn()
    const {result, unmount} = renderHook(() =>
      useDebouncedCallback(
        (hash: string) => {
          commitDraftWrite({capturedLessonId: 'frontmatter', currentLessonId: 'frontmatter', hash}, navigate)
        },
        {wait: 400},
      ),
    )

    act(() => {
      result.current('draft/pending')
    })
    act(() => {
      vi.advanceTimersByTime(200)
    })

    unmount()

    act(() => {
      vi.advanceTimersByTime(5000)
    })

    expect(navigate).not.toHaveBeenCalled()
  })

  it('performs the trailing write while the route stays mounted', () => {
    vi.useFakeTimers()
    const navigate = vi.fn()
    const {result} = renderHook(() =>
      useDebouncedCallback(
        (hash: string) => {
          commitDraftWrite({capturedLessonId: 'frontmatter', currentLessonId: 'frontmatter', hash}, navigate)
        },
        {wait: 400},
      ),
    )

    act(() => {
      result.current('draft/final')
    })
    act(() => {
      vi.advanceTimersByTime(400)
    })

    expect(navigate).toHaveBeenCalledWith('draft/final')
  })
})
