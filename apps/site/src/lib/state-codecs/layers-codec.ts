import {LAYER_KEYS, type LayerKey, type LayerVisibility} from '@/lib/rendered-doc/layer-inputs'

export const LAYERS_PARAM = 'layers'

const CODE_BY_KEY: Readonly<Record<LayerKey, string>> = {
  attribution: 'a',
  mapl: 'm',
  directives: 'd',
  drift: 'r',
}

const KEY_BY_CODE = new Map<string, LayerKey>(LAYER_KEYS.map((key) => [CODE_BY_KEY[key], key]))

const EMPTY_TOKEN = '0'

export const ALL_LAYERS_VISIBLE: LayerVisibility = {
  attribution: true,
  mapl: true,
  directives: true,
  drift: true,
}

export function encodeLayers(visibility: LayerVisibility): string {
  const enabled = LAYER_KEYS.filter((key) => visibility[key])
  if (enabled.length === LAYER_KEYS.length) return ''
  if (enabled.length === 0) return EMPTY_TOKEN
  return enabled.map((key) => CODE_BY_KEY[key]).join('')
}

export function decodeLayers(param: string | undefined): LayerVisibility {
  if (param === undefined || param === '') return ALL_LAYERS_VISIBLE
  if (param === EMPTY_TOKEN) {
    return {attribution: false, mapl: false, directives: false, drift: false}
  }
  const enabled = new Set<LayerKey>()
  for (const code of param) {
    const key = KEY_BY_CODE.get(code)
    if (key) enabled.add(key)
  }
  if (enabled.size === 0) return ALL_LAYERS_VISIBLE
  return {
    attribution: enabled.has('attribution'),
    mapl: enabled.has('mapl'),
    directives: enabled.has('directives'),
    drift: enabled.has('drift'),
  }
}

export function toggleLayer(visibility: LayerVisibility, key: LayerKey): LayerVisibility {
  return {...visibility, [key]: !visibility[key]}
}

export function enabledLayerValues(visibility: LayerVisibility): LayerKey[] {
  return LAYER_KEYS.filter((key) => visibility[key])
}
