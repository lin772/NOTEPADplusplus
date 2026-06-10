import Image from '@tiptap/extension-image'
import type { CommandProps } from '@tiptap/core'
import { NodeSelection, Plugin, PluginKey, type EditorState } from '@tiptap/pm/state'

const CORNER_PX = 16
const MIN_W = 48
const MAX_W = 2000

function getImageAtSelection(state: EditorState): { pos: number; attrs: Record<string, unknown> } | null {
  const sel = state.selection
  if (sel instanceof NodeSelection && sel.node.type.name === 'image') {
    return { pos: sel.from, attrs: sel.node.attrs as Record<string, unknown> }
  }
  const $from = sel.$from
  const after = $from.nodeAfter
  if (after?.type.name === 'image') {
    return { pos: $from.pos, attrs: after.attrs as Record<string, unknown> }
  }
  const before = $from.nodeBefore
  if (before?.type.name === 'image') {
    return { pos: $from.pos - before.nodeSize, attrs: before.attrs as Record<string, unknown> }
  }
  return null
}

export const ResizableImage = Image.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      width: {
        default: null,
        parseHTML: (element) => {
          const el = element as HTMLElement
          const data = el.getAttribute('data-width')
          if (data && /^\d+$/.test(data)) return data
          const style = el.getAttribute('style') || ''
          const m = style.match(/width\s*:\s*(\d+(?:\.\d+)?)\s*px/i)
          if (m) return String(Math.round(parseFloat(m[1])))
          const wa = el.getAttribute('width')
          if (wa && /^\d+$/.test(wa)) return wa
          return null
        },
        renderHTML: (attributes) => {
          const raw = attributes.width
          if (raw == null || raw === '') return {}
          const w = Math.round(parseFloat(String(raw)))
          if (!Number.isFinite(w) || w < 1) return {}
          return {
            'data-width': String(w),
            style: `width: ${w}px; max-width: 100%; height: auto; vertical-align: middle;`
          }
        }
      }
    }
  },

  addCommands() {
    return {
      ...this.parent?.(),
      setImage:
        (options: { src: string; alt?: string; title?: string; width?: string | number | null }) =>
        ({ commands }) => {
          const { width, ...rest } = options
          const attrs =
            width != null && String(width).trim() !== ''
              ? { ...rest, width: String(Math.round(parseFloat(String(width)))) }
              : { ...rest, width: null }
          return commands.insertContent({
            type: this.name,
            attrs
          })
        },
      scaleSelectedImage:
        (factor: number) =>
        ({ editor, state, tr, dispatch }: CommandProps) => {
          const hit = getImageAtSelection(state)
          if (!hit || !dispatch) return false
          const dom = editor.view.nodeDOM(hit.pos)
          const rectW = dom instanceof HTMLImageElement ? dom.clientWidth : 0
          const attrW = hit.attrs.width ? parseFloat(String(hit.attrs.width)) : 0
          const base = rectW > 0 ? rectW : attrW > 0 ? attrW : 320
          const newW = Math.round(Math.min(MAX_W, Math.max(MIN_W, base * factor)))
          dispatch(tr.setNodeMarkup(hit.pos, undefined, { ...hit.attrs, width: String(newW) }))
          return true
        },
      setSelectedImageWidth:
        (widthPx: number) =>
        ({ state, tr, dispatch }: CommandProps) => {
          const hit = getImageAtSelection(state)
          if (!hit || !dispatch) return false
          const newW = Math.round(Math.min(MAX_W, Math.max(MIN_W, widthPx)))
          dispatch(tr.setNodeMarkup(hit.pos, undefined, { ...hit.attrs, width: String(newW) }))
          return true
        },
      resetSelectedImageWidth:
        () =>
        ({ state, tr, dispatch }: CommandProps) => {
          const hit = getImageAtSelection(state)
          if (!hit || !dispatch) return false
          const next = { ...hit.attrs, width: null }
          dispatch(tr.setNodeMarkup(hit.pos, undefined, next))
          return true
        }
    }
  },

  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey('resizableImageCorner'),
        props: {
          handleDOMEvents: {
            mousedown: (view, event) => {
              const t = event.target
              if (!t || (t as HTMLElement).tagName !== 'IMG') return false
              const img = t as HTMLImageElement
              if (!view.dom.contains(img)) return false
              const rect = img.getBoundingClientRect()
              const ox = event.clientX - rect.left
              const oy = event.clientY - rect.top
              if (ox < rect.width - CORNER_PX || oy < rect.height - CORNER_PX) return false

              event.preventDefault()
              event.stopPropagation()

              let pos = -1
              view.state.doc.descendants((node, p) => {
                if (node.type.name !== 'image') return
                if (view.nodeDOM(p) === img) {
                  pos = p
                  return false
                }
              })
              if (pos < 0) return true

              const startX = event.clientX
              const startW =
                img.clientWidth ||
                parseFloat(img.getAttribute('data-width') || '0') ||
                Math.max(MIN_W, Math.round(rect.width)) ||
                200
              let lastW = Math.round(startW)

              const onMove = (e: MouseEvent) => {
                e.preventDefault()
                lastW = Math.round(Math.min(MAX_W, Math.max(MIN_W, startW + (e.clientX - startX))))
                img.style.width = `${lastW}px`
              }
              const onUp = () => {
                window.removeEventListener('mousemove', onMove)
                window.removeEventListener('mouseup', onUp)
                img.style.width = ''
                const { state } = view
                const node = state.doc.nodeAt(pos)
                if (!node || node.type.name !== 'image') return
                view.dispatch(
                  state.tr.setNodeMarkup(pos, undefined, {
                    ...node.attrs,
                    width: String(lastW)
                  })
                )
              }
              window.addEventListener('mousemove', onMove)
              window.addEventListener('mouseup', onUp)
              return true
            }
          }
        }
      })
    ]
  }
})
