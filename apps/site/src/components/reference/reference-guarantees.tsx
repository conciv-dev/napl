import type {ReactElement} from 'react'
import defaultMdxComponents from 'fumadocs-ui/mdx'

const Table = defaultMdxComponents.table

export interface ReferenceGuaranteesProps {
  caseNames: string[]
}

export function ReferenceGuarantees({caseNames}: ReferenceGuaranteesProps): ReactElement | null {
  if (caseNames.length === 0) return null
  return (
    <Table>
      <thead>
        <tr>
          <th>Guarantee</th>
        </tr>
      </thead>
      <tbody>
        {caseNames.map((name) => (
          <tr key={name}>
            <td>{name}</td>
          </tr>
        ))}
      </tbody>
    </Table>
  )
}
