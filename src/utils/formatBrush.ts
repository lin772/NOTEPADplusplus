import type { Editor } from '@tiptap/core'
import type { Mark } from '@tiptap/pm/model'

export type FormatMarkSnapshot = { type: string; attrs: Record<string, unknown> }

/** 当前工具栏支持的行内格式（与 RichEditorPanel 扩展一致） */
const INLINE_MARK_TYPES = ['bold', 'italic', 'underline', 'textStyle'] as const

function isKnownMarkType(t: string): t is (typeof INLINE_MARK_TYPES)[number] {
  return (INLINE_MARK_TYPES as readonly string[]).includes(t)
}

/**
 * 取选区内第一个文本节点的 marks，作为「格式刷」样本（与 Word 取首字符格式类似）。
 */
export function snapshotInlineFormatsFromEditor(editor: Editor): FormatMarkSnapshot[] | null {
  const { from, to, empty } = editor.state.selection
  if (empty || from >= to) return null

  let firstMarks: Mark[] = []
  let foundText = false
  editor.state.doc.nodesBetween(from, to, (node) => {
    if (node.isText) {
      foundText = true
      firstMarks = Array.from(node.marks as readonly Mark[])
      return false
    }
    return true
  })

  if (!foundText) return null
  const out: FormatMarkSnapshot[] = []
  for (const m of firstMarks) {
    if (!isKnownMarkType(m.type.name)) continue
    out.push({
      type: m.type.name,
      attrs: { ...(m.attrs as Record<string, unknown>) }
    })
  }
  return out
}

function cleanTextStyleAttrs(attrs: Record<string, unknown>): Record<string, unknown> {
  const o: Record<string, unknown> = {}
  for (const [k, v] of Object.entries(attrs)) {
    if (v !== null && v !== undefined && v !== '') o[k] = v
  }
  return o
}

/**
 * 将快照中的行内格式套到当前选区；快照为空数组表示清除上述类型格式。
 */
export function applyInlineFormatsToEditor(editor: Editor, snapshots: FormatMarkSnapshot[]): boolean {
  const { empty, from, to } = editor.state.selection
  if (empty || from >= to) return false

  let chain = editor.chain().focus()
  for (const name of INLINE_MARK_TYPES) {
    if (!snapshots.some((s) => s.type === name)) {
      chain = chain.unsetMark(name)
    }
  }
  for (const m of snapshots) {
    if (!isKnownMarkType(m.type)) continue
    if (m.type === 'textStyle') {
      const attrs = cleanTextStyleAttrs(m.attrs)
      if (Object.keys(attrs).length === 0) chain = chain.unsetMark('textStyle')
      else chain = chain.setMark('textStyle', attrs)
    } else {
      chain = chain.setMark(m.type)
    }
  }
  return chain.run()
}
