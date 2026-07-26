// @vitest-environment jsdom
import {afterEach, describe, expect, it, vi} from 'vitest'
import {act, cleanup, renderHook} from '@testing-library/react'
import {useDebouncedCallback} from '@tanstack/react-pacer'

afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

describe('pacer debounced write cancels on unmount', () => {
  it('runs the trailing write when the owner stays mounted', () => {
    vi.useFakeTimers()
    const write = vi.fn()
    const {result} = renderHook(() => useDebouncedCallback(write, {wait: 400}))

    act(() => {
      result.current('draft')
    })
    act(() => {
      vi.advanceTimersByTime(400)
    })

    expect(write).toHaveBeenCalledTimes(1)
    expect(write).toHaveBeenCalledWith('draft')
  })

  it('drops a scheduled write when the owner unmounts before the wait elapses', () => {
    vi.useFakeTimers()
    const write = vi.fn()
    const {result, unmount} = renderHook(() => useDebouncedCallback(write, {wait: 400}))

    act(() => {
      result.current('draft')
    })
    act(() => {
      vi.advanceTimersByTime(200)
    })

    unmount()

    act(() => {
      vi.advanceTimersByTime(5000)
    })

    expect(write).not.toHaveBeenCalled()
  })
})
