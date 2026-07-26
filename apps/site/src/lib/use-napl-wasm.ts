import {useQuery} from '@tanstack/react-query'
import {ensureNaplWasm} from './napl-wasm.browser'

export interface NaplWasmState {
  ready: boolean
  failed: boolean
  retry: () => void
}

export function useNaplWasmReady(): NaplWasmState {
  const query = useQuery({
    queryKey: ['napl-wasm'],
    queryFn: () => ensureNaplWasm().then(() => true),
    enabled: typeof window !== 'undefined',
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
    retry: false,
  })

  return {
    ready: query.data === true,
    failed: query.isError,
    retry: () => {
      void query.refetch()
    },
  }
}
