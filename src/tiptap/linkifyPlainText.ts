import { Extension, combineTransactionSteps, getChangedRanges, getMarksBetween } from '@tiptap/core'
import { find } from 'linkifyjs'
import { Plugin, PluginKey } from '@tiptap/pm/state'
import type { MarkType, Node as PMNode } from '@tiptap/pm/model'
const key = new PluginKey('linkifyPlainText')

function isSafeAutoHref(href: string): boolean {
  const h = href.trim().toLowerCase()
  return h.startsWith('https://') || h.startsWith('http://') || h.startsWith('mailto:')
}

function resolveTextblockPos(doc: PMNode, pos: number): number | null {
  if (doc.content.size === 0) return null
  const r = Math.min(Math.max(1, pos), doc.content.size)
  const $ = doc.resolve(r)
  for (let d = $.depth; d > 0; d--) {
    if ($.node(d).isTextblock) return $.before(d)
  }
  return null
}

/** 收集与变更区间相交的文本块起始位置 */
function collectOverlappingTextblocks(doc: PMNode, from: number, to: number): Set<number> {
  const out = new Set<number>()
  const lo = Math.min(from, to)
  const hi = Math.max(from, to)

  if (hi <= lo) {
    const bp = resolveTextblockPos(doc, lo)
    if (bp != null) out.add(bp)
    return out
  }

  let pos = lo
  while (pos < hi) {
    const bp = resolveTextblockPos(doc, pos)
    if (bp == null) break
    out.add(bp)
    const block = doc.nodeAt(bp)
    if (!block) break
    const next = bp + block.nodeSize
    if (next <= pos) break
    pos = next
  }

  return out
}

/**
 * 在纯文本段落中用 linkifyjs 识别 URL / 邮箱并加 Link 标记（不依赖「先打空格」的内置 autolink）。
 * 解决「访问https://…」「user@dom.com」紧贴中文仍无链接的问题。
 */
export const LinkifyPlainText = Extension.create({
  name: 'linkifyPlainText',

  addOptions() {
    return {
      defaultProtocol: 'https' as const
    }
  },

  addProseMirrorPlugins() {
    const defaultProtocol = this.options.defaultProtocol

    return [
      new Plugin({
        key,
        appendTransaction(transactions, oldState, newState) {
          const docChanged = transactions.some((tr) => tr.docChanged)
          if (!docChanged) return undefined
          if (transactions.some((tr) => tr.getMeta('preventAutolink'))) return undefined

          const linkType = newState.schema.marks.link as MarkType | undefined
          if (!linkType) return undefined

          const codeType = newState.schema.marks.code

          const transform = combineTransactionSteps(oldState.doc, [...transactions])
          const ranges = getChangedRanges(transform)
          const blockPosSet = new Set<number>()

          for (const { newRange } of ranges) {
            for (const p of collectOverlappingTextblocks(newState.doc, newRange.from, newRange.to)) {
              blockPosSet.add(p)
            }
          }

          const tr = newState.tr
          let changed = false

          for (const blockPos of blockPosSet) {
            const node = newState.doc.nodeAt(blockPos)
            if (!node || !node.isTextblock) continue

            const innerFrom = blockPos + 1
            const innerTo = blockPos + node.nodeSize - 1
            if (innerTo <= innerFrom) continue

            const text = newState.doc.textBetween(innerFrom, innerTo, '\ufffc', '\ufffc')
            if (!text) continue

            const found = find(text, { defaultProtocol })
            for (const item of found) {
              if (!item.isLink || !item.href || !isSafeAutoHref(item.href)) continue

              const from = innerFrom + item.start
              const to = innerFrom + item.end
              if (from >= to || from < innerFrom || to > innerTo) continue

              if (getMarksBetween(from, to, newState.doc).some((m) => m.mark.type === linkType)) continue
              if (codeType && newState.doc.rangeHasMark(from, to, codeType)) continue

              tr.addMark(from, to, linkType.create({ href: item.href }))
              changed = true
            }
          }

          return changed ? tr : undefined
        }
      })
    ]
  }
})
