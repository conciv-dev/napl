export interface TutorialLessonMeta {
  id: string
  dir: string
  slug: string[]
  part: number
  partTitle: string
  order: number
  title: string
  objective: string
  engine: 'none' | 'replay' | 'live'
  checkCount: number
  completeOnVisit: boolean
}

export interface TutorialPart {
  part: number
  title: string
  lessonIds: string[]
}

export const tutorialLessons: TutorialLessonMeta[] = [
  {
    "id": "what-is-a-prompt",
    "dir": "01-what-is-a-prompt",
    "slug": [
      "01-what-is-a-prompt",
      "lesson"
    ],
    "part": 1,
    "partTitle": "First prompt",
    "order": 1,
    "title": "What is a prompt?",
    "objective": "Read a complete NAPL prompt from top to bottom.",
    "engine": "none",
    "checkCount": 0,
    "completeOnVisit": true
  },
  {
    "id": "frontmatter",
    "dir": "02-frontmatter",
    "slug": [
      "02-frontmatter",
      "lesson"
    ],
    "part": 1,
    "partTitle": "First prompt",
    "order": 2,
    "title": "Make it parse",
    "objective": "Fix the frontmatter so the prompt parses cleanly.",
    "engine": "none",
    "checkCount": 1,
    "completeOnVisit": false
  },
  {
    "id": "name-your-module",
    "dir": "03-name-your-module",
    "slug": [
      "03-name-your-module",
      "lesson"
    ],
    "part": 1,
    "partTitle": "First prompt",
    "order": 3,
    "title": "Name your module",
    "objective": "Give the prompt a module name so it identifies itself.",
    "engine": "none",
    "checkCount": 2,
    "completeOnVisit": false
  },
  {
    "id": "the-body-is-the-spec",
    "dir": "04-the-body-is-the-spec",
    "slug": [
      "04-the-body-is-the-spec",
      "lesson"
    ],
    "part": 1,
    "partTitle": "First prompt",
    "order": 4,
    "title": "The body is the spec",
    "objective": "Write the sentence that tells the agent what to build.",
    "engine": "none",
    "checkCount": 2,
    "completeOnVisit": false
  }
]

export const tutorialParts: TutorialPart[] = [
  {
    "part": 1,
    "title": "First prompt",
    "lessonIds": [
      "what-is-a-prompt",
      "frontmatter",
      "name-your-module",
      "the-body-is-the-spec"
    ]
  }
]

export const firstLessonId = "what-is-a-prompt"

export const lessonById = (id: string): TutorialLessonMeta | undefined =>
  tutorialLessons.find((lesson) => lesson.id === id)
