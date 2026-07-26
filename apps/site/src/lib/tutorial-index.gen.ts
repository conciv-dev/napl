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
  },
  {
    "id": "exact-behavior-in-prose",
    "dir": "05-exact-behavior-in-prose",
    "slug": [
      "05-exact-behavior-in-prose",
      "lesson"
    ],
    "part": 3,
    "partTitle": "The contract",
    "order": 1,
    "title": "Exact behavior in prose",
    "objective": "State the within-limit boundary so the generated code is a translation, not a guess.",
    "engine": "none",
    "checkCount": 1,
    "completeOnVisit": false
  },
  {
    "id": "the-gates",
    "dir": "06-the-gates",
    "slug": [
      "06-the-gates",
      "lesson"
    ],
    "part": 3,
    "partTitle": "The contract",
    "order": 2,
    "title": "The gates",
    "objective": "Understand the gates that run around each generation, and why they refuse.",
    "engine": "none",
    "checkCount": 0,
    "completeOnVisit": true
  },
  {
    "id": "targets-and-layout",
    "dir": "07-targets-and-layout",
    "slug": [
      "07-targets-and-layout",
      "lesson"
    ],
    "part": 3,
    "partTitle": "The contract",
    "order": 3,
    "title": "Targets and layout",
    "objective": "Add rust to the targets and group the clock into the time crate.",
    "engine": "none",
    "checkCount": 2,
    "completeOnVisit": false
  },
  {
    "id": "when-code-drifts",
    "dir": "08-when-code-drifts",
    "slug": [
      "08-when-code-drifts",
      "lesson"
    ],
    "part": 4,
    "partTitle": "Drift",
    "order": 1,
    "title": "When code drifts",
    "objective": "Read a drift report and understand what it is telling you.",
    "engine": "none",
    "checkCount": 0,
    "completeOnVisit": true
  },
  {
    "id": "reconcile-amend",
    "dir": "09-reconcile-amend",
    "slug": [
      "09-reconcile-amend",
      "lesson"
    ],
    "part": 4,
    "partTitle": "Drift",
    "order": 2,
    "title": "Reconcile the improvement",
    "objective": "Understand how reconcile folds a real improvement back into the prompt.",
    "engine": "none",
    "checkCount": 0,
    "completeOnVisit": true
  },
  {
    "id": "discarding-drift",
    "dir": "10-discarding-drift",
    "slug": [
      "10-discarding-drift",
      "lesson"
    ],
    "part": 4,
    "partTitle": "Drift",
    "order": 3,
    "title": "Discarding drift",
    "objective": "Understand how a forced regeneration discards drift the honest way.",
    "engine": "none",
    "checkCount": 0,
    "completeOnVisit": true
  },
  {
    "id": "blame-and-the-journal",
    "dir": "11-blame-and-the-journal",
    "slug": [
      "11-blame-and-the-journal",
      "lesson"
    ],
    "part": 5,
    "partTitle": "History",
    "order": 1,
    "title": "Blame and the journal",
    "objective": "Understand how the journal and blame trace a line back to its source.",
    "engine": "none",
    "checkCount": 0,
    "completeOnVisit": true
  },
  {
    "id": "finish-the-module",
    "dir": "12-finish-the-module",
    "slug": [
      "12-finish-the-module",
      "lesson"
    ],
    "part": 6,
    "partTitle": "Capstone",
    "order": 1,
    "title": "Finish the module",
    "objective": "Understand the insert, run, sharpen rhythm that completes a module.",
    "engine": "none",
    "checkCount": 1,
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
  },
  {
    "part": 3,
    "title": "The contract",
    "lessonIds": [
      "exact-behavior-in-prose",
      "the-gates",
      "targets-and-layout"
    ]
  },
  {
    "part": 4,
    "title": "Drift",
    "lessonIds": [
      "when-code-drifts",
      "reconcile-amend",
      "discarding-drift"
    ]
  },
  {
    "part": 5,
    "title": "History",
    "lessonIds": [
      "blame-and-the-journal"
    ]
  },
  {
    "part": 6,
    "title": "Capstone",
    "lessonIds": [
      "finish-the-module"
    ]
  }
]

export const firstLessonId = "what-is-a-prompt"

export const lessonById = (id: string): TutorialLessonMeta | undefined =>
  tutorialLessons.find((lesson) => lesson.id === id)
