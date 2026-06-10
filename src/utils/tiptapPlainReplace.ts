import type { Editor, JSONContent } from '@tiptap/core'

const BLOCK_SEP = '\n'

/** 与 searchText / getText 一致：按块用换行拼接的纯文本长度与索引 */
export function editorPlainText(editor: Editor): string {
  return editor.getText({ blockSeparator: BLOCK_SEP })
}

/**
 * 将「按 blockSeparator 计数的字符偏移」映射为文档内位置（0 … doc.content.size）。
 */
export function plainOffsetToDocPos(editor: Editor, plainOffset: number): number | null {
  const doc = editor.state.doc
  const maxPos = doc.content.size
  const maxLen = doc.textBetween(0, maxPos, BLOCK_SEP).length

  if (plainOffset <= 0) return 0
  if (plainOffset >= maxLen) return maxPos

  let lo = 0
  let hi = maxPos
  while (lo < hi) {
    const mid = Math.floor((lo + hi) / 2)
    const len = doc.textBetween(0, mid, BLOCK_SEP).length
    if (len < plainOffset) lo = mid + 1
    else hi = mid
  }
  return lo
}

function insertionContent(replacement: string): string | JSONContent[] {
  if (!replacement.includes('\n')) return replacement
  return replacement.split('\n').map((line) => ({
    type: 'paragraph',
    content: line.length > 0 ? [{ type: 'text', text: line }] : []
  }))
}

/**
 * 在编辑器内按「与 getText 一致的纯文本区间」替换，尽量保留其余位置的富文本结构。
 */
export function replacePlainRangeInEditor(
  editor: Editor,
  fromPlain: number,
  toPlain: number,
  replacement: string
): boolean {
  const from = plainOffsetToDocPos(editor, fromPlain)
  const to = plainOffsetToDocPos(editor, toPlain)
  if (from === null || to === null || from > to) return false

  const payload = insertionContent(replacement)
  return editor.chain().focus().deleteRange({ from, to }).insertContentAt(from, payload).run()
}
