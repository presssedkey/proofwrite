// Local prompt benchmark corpus: eight realistic English and Spanish drafts spanning
// essays, technical notes, email, narrative dialogue, clean copy, and ghosted/headed text.

export const BENCHMARK_CORPUS = [
  {
    id: 'en-essay',
    lang: 'en',
    genre: 'essay',
    html:
      '<p># Why first drafts fight back</p><p><br></p>' +
      '<p>Most of the friction in a first draft comes from wanting every sentence to sound finished before you even know what you think. In reality, writing is basically a way of discovering the shape of an argument while you are still moving.</p><p><br></p>' +
      '<p>When you stop at every clause to polish a phrase, you kind of lose the thread of what mattered in the first place, which is honestly a very common trap that almost every writer falls into at one point or another when they sit down to write something important. That slows everything down.</p><p><br></p>' +
      '<p>## Keeping options on the page</p><p><br></p>' +
      '<p>Leaving two or three rough options beside a word lets the draft keep moving without committing too early. It is a simple habit. The optimization of cognitive throughput in iterative prose composition becomes noticeably easier once you stop treating every sentence as stone.</p>',
    alternatives: [
      { scope: 'word', find: 'friction' },
      { scope: 'sentence', find: 'Leaving two or three rough options beside a word lets the draft keep moving without committing too early.' },
      { scope: 'paragraph', find: 'Most of the friction in a first draft comes from wanting every sentence to sound finished before you even know what you think. In reality, writing is basically a way of discovering the shape of an argument while you are still moving.' },
    ],
    proof: ['trim', 'weak', 'long', 'tone', 'filler'],
    expect: {
      toneKeywords: ['optimization', 'cognitive throughput', 'iterative prose composition'],
      fillerKeywords: ['basically', 'kind of', 'honestly', 'In reality'],
    },
  },
  {
    id: 'es-essay',
    lang: 'es',
    genre: 'essay',
    html:
      '<p># Escribir sin frenar cada cinco palabras</p><p><br></p>' +
      '<p>Casi toda la tensión de un primer borrador nace de querer que cada frase suene definitiva desde el primer intento. En realidad, escribir es básicamente una forma de averiguar qué piensas mientras avanzas.</p><p><br></p>' +
      '<p>Cuando te detienes en cada coma para pulir un adjetivo, pierdes el pulso de la idea principal. Es algo que pasa todo el tiempo. La implementación de sinergias redaccionales de alto impacto no sirve de nada si el texto todavía no dice nada concreto.</p><p><br></p>' +
      '<p>## Dejar el juicio para después</p><p><br></p>' +
      '<p>Separar el momento de escribir del momento de corregir, que por así decirlo suele ser lo que más cuesta al principio cuando uno todavía duda de cada frase que pone en la página, cambia por completo el ritmo del trabajo.</p>',
    alternatives: [
      { scope: 'word', find: 'tensión' },
      { scope: 'sentence', find: 'Cuando te detienes en cada coma para pulir un adjetivo, pierdes el pulso de la idea principal.' },
      { scope: 'paragraph', find: 'Casi toda la tensión de un primer borrador nace de querer que cada frase suene definitiva desde el primer intento. En realidad, escribir es básicamente una forma de averiguar qué piensas mientras avanzas.' },
    ],
    proof: ['trim', 'weak', 'tone', 'filler'],
    expect: {
      toneKeywords: ['sinergias redaccionales', 'alto impacto'],
      fillerKeywords: ['En realidad', 'básicamente', 'por así decirlo'],
    },
  },
  {
    id: 'en-technical',
    lang: 'en',
    genre: 'technical',
    html:
      '<p># Streaming IPC in Tauri</p><p><br></p>' +
      '<p>Teh Rust client streams SSE chunks from reqwest straight over a Tauri IPC channel without buffering the the whole response in memory. On Linux with WebKitGTK, disabling DMABUF avoids blank frames on older NVIDIA drivers.</p><p><br></p>' +
      '<p>Credentials stay in the OS keyring and serde only serializes public metadata back to the webview. A seperate fallback file with 0600 permissions is used only when no Secret Service daemon is running.</p>',
    alternatives: [
      { scope: 'word', find: 'buffering' },
    ],
    proof: ['typos', 'convoluted'],
    expect: {
      typos: {
        mustFind: ['Teh', 'the the', 'seperate'],
        mustIgnore: ['Tauri', 'IPC', 'reqwest', 'WebKitGTK', 'DMABUF', 'serde', 'webview', '0600'],
      },
    },
  },
  {
    id: 'es-email',
    lang: 'es',
    genre: 'email',
    html:
      '<p>Hola Marta,</p><p><br></p>' +
      '<p>Quería escribirte para ver si por casualidad habia alguna novedad sobre el el calendario del lanzamiento de marzo. En principio creo que podríamos cerrar el alcance el jueves, pero necesito confirmar con diseño antes de bloquear la fecha.</p><p><br></p>' +
      '<p>Si te parece bien , revisamos los dos puntos pendientes en quince minutos mañana por la mañana y dejamos la lista cerrada.</p>',
    alternatives: [
      { scope: 'sentence', find: 'En principio creo que podríamos cerrar el alcance el jueves, pero necesito confirmar con diseño antes de bloquear la fecha.' },
    ],
    proof: ['typos', 'filler', 'trim'],
    expect: {
      typos: {
        mustFind: ['habia', 'el el', ' ,'],
        mustIgnore: ['Marta', 'marzo', 'jueves'],
      },
    },
  },
  {
    id: 'en-narrative',
    lang: 'en',
    genre: 'narrative',
    html:
      '<p># Rain on the platform</p><p><br></p>' +
      '<p>The station clock clicked past seven while the last commuter folded his umbrella. "I kind of thought maybe we should just take the next train," Mara said, watching the empty tracks.</p><p><br></p>' +
      '<p>Tomas did not answer right away. He was actually, basically waiting to see if the signal down the bend would turn green before the wind shifted again.</p>',
    alternatives: [
      { scope: 'word', find: 'clicked' },
      { scope: 'sentence', find: 'The station clock clicked past seven while the last commuter folded his umbrella.' },
    ],
    proof: ['filler', 'tone'],
    expect: {
      dialogueQuotes: ['I kind of thought maybe we should just take the next train'],
    },
  },
  {
    id: 'es-narrative',
    lang: 'es',
    genre: 'narrative',
    html:
      '<p># Último tren a León</p><p><br></p>' +
      '<p>El andén olía a hierro mojado y café recalentado. «La verdad es que yo casi prefiero esperar al de las nueve», dijo Elena sin apartar la vista del tablero.</p><p><br></p>' +
      '<p>Mateo asintió despacio, aunque en el fondo sabía perfectamente que, debido a la falta de consideración previa respecto a la disponibilidad de conexiones nocturnas, no quedaba ningún otro tren después de las ocho.</p>',
    alternatives: [
      { scope: 'word', find: 'despacio' },
    ],
    proof: ['convoluted', 'filler', 'tone'],
    expect: {
      dialogueQuotes: ['La verdad es que yo casi prefiero esperar al de las nueve'],
    },
  },
  {
    id: 'en-clean',
    lang: 'en',
    genre: 'clean',
    html:
      '<p># Short notes hold up</p><p><br></p>' +
      '<p>Good editing starts with removing what the reader already knows. Keep the concrete verb, drop the warm-up clause, and let the next sentence carry the weight.</p><p><br></p>' +
      '<p>When a draft feels heavy, the problem is rarely the vocabulary. It is usually three sentences doing the job of one.</p>',
    alternatives: [
      { scope: 'sentence', find: 'When a draft feels heavy, the problem is rarely the vocabulary.' },
    ],
    proof: ['typos', 'filler', 'convoluted'],
    expect: {
      typos: {
        mustFind: [],
        maxFixes: 0,
      },
    },
  },
  {
    id: 'es-headings-ghost',
    lang: 'es',
    genre: 'essay',
    html:
      '<p># Notas sobre edición</p><p><br></p>' +
      '<p>## Primera pasada</p><p><br></p>' +
      '<p>Leer en voz alta <span data-ghost>aunque al principio dé un poco de vergüenza </span>destapa al instante las frases que tropiezan. No hace falta cambiar el estilo entero, solo quitar el peso muerto.</p><p><br></p>' +
      '<p>## Segunda pasada</p><p><br></p>' +
      '<p>Cuando ya sobra poco, elegir un verbo preciso vale más que tres adjetivos seguidos.</p>',
    alternatives: [
      {
        scope: 'word',
        find: 'destapa',
        existing: ['destapa', 'revela'],
      },
      {
        scope: 'paragraph',
        find: 'Leer en voz alta destapa al instante las frases que tropiezan. No hace falta cambiar el estilo entero, solo quitar el peso muerto.',
        existing: [
          'Leer en voz alta destapa al instante las frases que tropiezan. No hace falta cambiar el estilo entero, solo quitar el peso muerto.',
          'Al leer en voz alta saltan de inmediato las frases torpes; basta con aligerarlas sin tocar tu voz.',
        ],
      },
    ],
    proof: ['trim', 'weak'],
    expect: {},
  },
  {
    id: 'en-argument',
    lang: 'en',
    genre: 'argument',
    html:
      '<p># Why growth comes before redistribution</p><p><br></p>' +
      '<p>Over the last twenty years, 97 percent of our export basket has stayed locked in the same primary commodities. We cannot redistribute what the economy has not yet produced.</p><p><br></p>' +
      '<p>Private entrepreneurs alone should never carry the burden of social safety nets; only clear public institutions set fair rules for everyone. At the same time, government programs should be kept entirely out of distribution so markets can allocate capital without interference.</p>',
    alternatives: [
      {
        scope: 'paragraph',
        find: 'Over the last twenty years, 97 percent of our export basket has stayed locked in the same primary commodities. We cannot redistribute what the economy has not yet produced.',
        cue: 'less defensive, emphasize long-term incentives',
      },
    ],
    proof: ['contradictions', 'unsourced', 'objections'],
    expect: {},
  },
  {
    id: 'es-argument',
    lang: 'es',
    genre: 'argument',
    html:
      '<p># Reglas claras antes que buenos deseos</p><p><br></p>' +
      '<p>El empleo agrícola cayó a la mitad entre 2019 y 2025, pero los ingresos promedio nunca despegaron porque la gente simplemente pasó a otros sectores de baja productividad.</p><p><br></p>' +
      '<p>La solución no depende de cambiar los valores de las personas sino de diseñar incentivos institucionales sólidos. Por eso nuestra primera prioridad debe ser lanzar una campaña moral para que los líderes actúen con integridad.</p>',
    alternatives: [
      {
        scope: 'sentence',
        find: 'La solución no depende de cambiar los valores de las personas sino de diseñar incentivos institucionales sólidos.',
        cue: 'más directo y concreto',
      },
    ],
    proof: ['contradictions', 'unsourced', 'objections'],
    expect: {},
  },
];
