import {LazyMotion, MotionConfig} from 'motion/react'
import type {ReactNode} from 'react'

const loadFeatures = () => import('./napl-motion-features').then((mod) => mod.domMax)

export function NaplMotionProvider({children}: {children: ReactNode}) {
  return (
    <LazyMotion features={loadFeatures} strict>
      <MotionConfig reducedMotion="user">{children}</MotionConfig>
    </LazyMotion>
  )
}
