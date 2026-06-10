import { Extension } from '@tiptap/core'
import { Plugin, PluginKey } from '@tiptap/pm/state'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import type { Node as PMNode } from '@tiptap/pm/model'

export type SearchHighlightRange = { from: number; to: number; current: boolean }

const META = 'searchHighlightUpdate'

function buildDecorationSet(doc: PMNode, ranges: SearchHighlightRange[]): DecorationSet {
  const decos: Decoration[] = []
  for (const r of ranges) {
    if (r.from >= r.to || r.from < 0 || r.to > doc.content.size) continue
    try {
      decos.push(
        Decoration.inline(r.from, r.to, {
          class: r.current ? 'search-hit-current' : 'search-hit'
        })
      )
    } catch {
      /* 跨块等非法区间则跳过 */
    }
  }
  return DecorationSet.create(doc, decos)
}

const decoKey = new PluginKey<DecorationSet>('searchHighlightPlugin')

export const SearchHighlight = Extension.create({
  name: 'searchHighlight',

  addCommands() {
    return {
      setSearchHighlightRanges:
        (ranges: SearchHighlightRange[]) =>
        ({ tr, state, dispatch }) => {
          if (!dispatch) return true
          const deco = buildDecorationSet(state.doc, ranges)
          tr.setMeta(META, deco)
          dispatch(tr)
          return true
        },
      clearSearchHighlight:
        () =>
        ({ tr, dispatch }) => {
          if (!dispatch) return true
          tr.setMeta(META, DecorationSet.empty)
          dispatch(tr)
          return true
        }
    }
  },

  addProseMirrorPlugins() {
    return [
      new Plugin<DecorationSet>({
        key: decoKey,
        state: {
          init: () => DecorationSet.empty,
          apply(tr, old, _oldState, newState) {
            const incoming = tr.getMeta(META) as DecorationSet | undefined
            if (incoming !== undefined) return incoming
            if (tr.docChanged) return old.map(tr.mapping, newState.doc)
            return old
          }
        },
        props: {
          decorations(state) {
            return decoKey.getState(state) ?? DecorationSet.empty
          }
        }
      })
    ]
  }
})

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    searchHighlight: {
      setSearchHighlightRanges: (ranges: SearchHighlightRange[]) => ReturnType
      clearSearchHighlight: () => ReturnType
    }
  }
}
