import {useReducer} from 'react'

function keepCurrent<T>(current: T): T {
  return current
}

function invokeFactory<T>(factory: () => T): T {
  return factory()
}

export function useStable<T>(create: () => T): T {
  const [value] = useReducer(keepCurrent<T>, create, invokeFactory<T>)
  return value
}
