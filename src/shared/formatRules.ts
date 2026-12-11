export type ComposerFormatMode = 'bold' | 'italic' | 'under' | 'strike' | 'code' | 'spoiler' | 'quote'

export interface FormatResult {
  text: string
  caret: number
}

const MARK: Record<Exclude<ComposerFormatMode, 'quote'>, string> = {
  bold: '**',
  italic: '*',
  under: '__',
  strike: '~~',
  code: '`',
  spoiler: '||',
}

/** Aplica/remove a formatação no trecho e devolve o novo caret. */
export function applyFormat(
  text: string,
  start: number,
  end: number,
  mode: ComposerFormatMode,
): FormatResult {
  const from = Math.max(0, Math.min(start, text.length))
  const to = Math.max(from, Math.min(end, text.length))
  if (mode === 'quote') {
    const lineStart = text.lastIndexOf('\n', from - 1) + 1
    if (text.startsWith('> ', lineStart)) {
      return {
        text: text.slice(0, lineStart) + text.slice(lineStart + 2),
        caret: Math.max(lineStart, to - 2),
      }
    }
    return { text: text.slice(0, lineStart) + '> ' + text.slice(lineStart), caret: to + 2 }
  }
  const mark = MARK[mode]
  const sel = text.slice(from, to)
  const before = text.slice(Math.max(0, from - mark.length), from)
  const after = text.slice(to, to + mark.length)
  if (before === mark && after === mark) {
    return {
      text: text.slice(0, from - mark.length) + sel + text.slice(to + mark.length),
      caret: from - mark.length,
    }
  }
  if (!sel) {
    return { text: text.slice(0, from) + mark + mark + text.slice(to), caret: from + mark.length }
  }
  const next = text.slice(0, from) + mark + sel + mark + text.slice(to)
  return { text: next, caret: from + mark.length + sel.length + mark.length }
}
