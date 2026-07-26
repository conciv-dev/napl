import type {LanguageInput} from 'shiki'
import maplGrammar from '../mapl.tmLanguage.json' with {type: 'json'}
import naplGrammar from '../napl.tmLanguage.json' with {type: 'json'}
import naplHelpGrammar from '../napl-help.tmLanguage.json' with {type: 'json'}

export {maplGrammar, naplGrammar, naplHelpGrammar}

export const naplLanguage = {
  ...naplGrammar,
  aliases: ['napl', '🧑'],
} satisfies LanguageInput

export const maplLanguage = {
  ...maplGrammar,
  aliases: ['mapl', '🤖'],
} satisfies LanguageInput

export const naplHelpLanguage = {
  ...naplHelpGrammar,
} satisfies LanguageInput

export interface LanguageLoader {
  loadLanguage(...languages: LanguageInput[]): Promise<void>
}

export const loadNaplLanguages = async (highlighter: LanguageLoader): Promise<void> => {
  await highlighter.loadLanguage(naplLanguage, maplLanguage, naplHelpLanguage)
}
