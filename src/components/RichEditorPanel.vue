<script setup lang="ts">
import { watch, onBeforeUnmount, nextTick, ref, computed } from 'vue'
import { useEditor, EditorContent } from '@tiptap/vue-3'
import StarterKit from '@tiptap/starter-kit'
import Underline from '@tiptap/extension-underline'
import TextStyle from '@tiptap/extension-text-style'
import Color from '@tiptap/extension-color'
import { ResizableImage } from '../tiptap/resizableImage'
import Placeholder from '@tiptap/extension-placeholder'
import Link from '@tiptap/extension-link'
import { LinkifyPlainText } from '../tiptap/linkifyPlainText'
import type { EditorView } from '@tiptap/pm/view'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { FontSize } from '../tiptap/fontSize'
import { FontFamily } from '../tiptap/fontFamily'
import { EDITOR_FONT_OPTIONS, editorFontStackById } from '../constants/editorFonts'
import { SearchHighlight } from '../tiptap/searchHighlight'
import { FileAttachment } from '../tiptap/fileAttachment'
import { copyAttachmentToNote, openNoteAttachment, deleteNoteAttachment, requestPrimaryNewNote } from '../store'

const props = defineProps<{
  modelValue: string
  /** 当前笔记路径；仅在此变化时从外部 setContent，避免与输入形成环导致叠字、错乱 */
  notePath: string
  /** .txt 时禁止插入图片 */
  plainTextNote: boolean
}>()

const emit = defineEmits<{
  'update:modelValue': [value: string]
  /** 首次进入防抖窗口时发出：用于立即标记 isDirty / 调度自动保存，而不必每键更新整段 HTML 到 store */
  'dirty-touch': []
  history: [{ canUndo: boolean; canRedo: boolean }]
}>()

/** 合并写入父级 v-model，减轻大文档下每键触发 Vue/store 全量更新的成本 */
const MODEL_EMIT_DEBOUNCE_MS = 160
let modelEmitTimer: ReturnType<typeof setTimeout> | null = null
let pendingEmitHtml: string | null = null
/** 与 pendingEmitHtml 对应的笔记路径，避免切换笔记后误把旧 HTML 写入新笔记 state */
let pendingOriginPath = ''

let historyRaf = 0
function scheduleHistoryFromEditor() {
  if (historyRaf) return
  historyRaf = requestAnimationFrame(() => {
    historyRaf = 0
    const ed = editor.value
    if (!ed) return
    emit('history', { canUndo: ed.can().undo(), canRedo: ed.can().redo() })
  })
}

function flushPendingModelEmit() {
  if (modelEmitTimer) {
    clearTimeout(modelEmitTimer)
    modelEmitTimer = null
  }
  if (pendingEmitHtml !== null) {
    if (props.notePath === pendingOriginPath) {
      emit('update:modelValue', pendingEmitHtml)
    }
    pendingEmitHtml = null
  }
}

function scheduleModelEmit(html: string) {
  lastEmittedHtml.value = html
  if (pendingEmitHtml === null) {
    pendingOriginPath = props.notePath
    emit('dirty-touch')
  }
  pendingEmitHtml = html
  if (modelEmitTimer) clearTimeout(modelEmitTimer)
  modelEmitTimer = setTimeout(() => {
    modelEmitTimer = null
    const h = pendingEmitHtml
    pendingEmitHtml = null
    if (h !== null && props.notePath === pendingOriginPath) {
      emit('update:modelValue', h)
    }
    scheduleHistoryFromEditor()
  }, MODEL_EMIT_DEBOUNCE_MS)
}

const fontSizes = ['12px', '14px', '16px', '18px', '20px', '24px', '28px']

/** 主色预设：单击即应用到选区（或光标后输入） */
const PRESET_TEXT_COLORS = [
  '#24292f',
  '#e6edf3',
  '#8b949e',
  '#f85149',
  '#ff7b72',
  '#ffa657',
  '#d29922',
  '#56d364',
  '#3fb950',
  '#58a6ff',
  '#79c0ff',
  '#a371f7',
  '#db61a2'
]

const colorPanelOpen = ref(false)
const colorValue = ref('#58a6ff')
const colorWrapRef = ref<HTMLElement | null>(null)

let colorPanelOutsideBound = false
function unbindColorPanelOutside() {
  if (!colorPanelOutsideBound) return
  document.removeEventListener('mousedown', onColorPanelDocMousedown, true)
  colorPanelOutsideBound = false
}

function onColorPanelDocMousedown(e: MouseEvent) {
  const wrap = colorWrapRef.value
  if (!wrap || wrap.contains(e.target as Node)) return
  colorPanelOpen.value = false
  unbindColorPanelOutside()
}

function syncColorFromEditor() {
  const ed = editor.value
  if (!ed) return
  const { color } = ed.getAttributes('textStyle') as { color?: string }
  if (color && typeof color === 'string' && color.trim()) {
    colorValue.value = color.trim()
  }
}

function onColorTriggerClick() {
  if (colorPanelOpen.value) {
    colorPanelOpen.value = false
    unbindColorPanelOutside()
    return
  }
  syncColorFromEditor()
  const ed = editor.value
  if (ed && !ed.state.selection.empty) {
    ed.chain().focus().setColor(colorValue.value).run()
  }
  colorPanelOpen.value = true
  nextTick(() => {
    if (!colorPanelOutsideBound) {
      document.addEventListener('mousedown', onColorPanelDocMousedown, true)
      colorPanelOutsideBound = true
    }
  })
}

function applyPresetColor(hex: string) {
  colorValue.value = hex
  editor.value?.chain().focus().setColor(hex).run()
}

function onNativeColorInput(e: Event) {
  const v = (e.target as HTMLInputElement).value
  colorValue.value = v
  editor.value?.chain().focus().setColor(v).run()
}

/** 供 handleDOMEvents 使用，避免闭包拿到过期的笔记路径 */
const notePathRef = ref('')
watch(
  () => props.notePath,
  (p) => {
    notePathRef.value = p || ''
  },
  { immediate: true }
)

const PASTE_IMAGE_MAX_EDGE = 1920
const PASTE_IMAGE_JPEG_QUALITY = 0.82

function readFileAsDataURL(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })
}

/** 粘贴大图时缩放并转 JPEG，降低内存与渲染压力 */
async function compressClipboardImageFile(file: File): Promise<string> {
  const tryBitmap = async () => {
    const bitmap = await createImageBitmap(file)
    try {
      let { width, height } = bitmap
      const maxE = PASTE_IMAGE_MAX_EDGE
      if (width > maxE || height > maxE) {
        const scale = Math.min(maxE / width, maxE / height)
        width = Math.max(1, Math.round(width * scale))
        height = Math.max(1, Math.round(height * scale))
      }
      const canvas = document.createElement('canvas')
      canvas.width = width
      canvas.height = height
      const ctx = canvas.getContext('2d')
      if (!ctx) return readFileAsDataURL(file)
      ctx.drawImage(bitmap, 0, 0, width, height)
      let q = PASTE_IMAGE_JPEG_QUALITY
      let dataUrl = canvas.toDataURL('image/jpeg', q)
      while (dataUrl.length > 2_400_000 && q > 0.45) {
        q -= 0.1
        dataUrl = canvas.toDataURL('image/jpeg', q)
      }
      return dataUrl
    } finally {
      bitmap.close()
    }
  }

  try {
    if (file.size < 200_000 && file.type !== 'image/png') {
      return readFileAsDataURL(file)
    }
    return await tryBitmap()
  } catch {
    return readFileAsDataURL(file)
  }
}

function removeFileAttachmentNode(view: EditorView, relativePath: string) {
  const { state, dispatch } = view
  let delFrom = -1
  let delTo = -1
  state.doc.descendants((node, pos) => {
    if (node.type.name === 'fileAttachment' && node.attrs.relativePath === relativePath) {
      delFrom = pos
      delTo = pos + node.nodeSize
      return false
    }
  })
  if (delFrom >= 0) {
    dispatch(state.tr.delete(delFrom, delTo))
  }
}

/** 必须在 useEditor 之前声明：onUpdate 会写入，用于与父级 modelValue 对比避免同步环路 */
const lastEmittedHtml = ref<string | null>(null)

/** 正文区右键菜单 */
const BODY_CTX_MENU_W = 240
const bodyCtxMenu = ref({ open: false, x: 0, y: 0 })
const bodyCanUndo = ref(false)
const richBodyRef = ref<HTMLElement | null>(null)

let detachBodyContextMenu: (() => void) | null = null
let bodyCtxOpenGuard = 0

function closeBodyContextMenu() {
  bodyCtxMenu.value.open = false
}

function openBodyContextMenu(e: MouseEvent) {
  e.preventDefault()
  const now = Date.now()
  if (now - bodyCtxOpenGuard < 40) return
  bodyCtxOpenGuard = now

  const pad = 8
  const x = Math.min(e.clientX, window.innerWidth - BODY_CTX_MENU_W - pad)
  const y = Math.min(e.clientY, window.innerHeight - 320)
  bodyCanUndo.value = editor.value?.can().undo() ?? false
  bodyCtxMenu.value = { open: true, x: Math.max(pad, x), y: Math.max(pad, y) }
}

function bindBodyContextMenuTarget(el: HTMLElement): () => void {
  const handler = (e: Event) => openBodyContextMenu(e as MouseEvent)
  el.addEventListener('contextmenu', handler, true)
  return () => el.removeEventListener('contextmenu', handler, true)
}

function syncBodyContextMenuListeners() {
  detachBodyContextMenu?.()
  detachBodyContextMenu = null
  const el = richBodyRef.value
  if (!el || !editor.value) return
  detachBodyContextMenu = bindBodyContextMenuTarget(el)
}

const editor = useEditor({
  extensions: [
    StarterKit.configure({
      heading: false,
      codeBlock: false
    }),
    Underline,
    TextStyle.configure({
      /** 合并嵌套 span 的 style，避免从磁盘加载的 color/fontSize 解析丢失 */
      mergeNestedSpanStyles: true
    }),
    Color,
    FontSize,
    FontFamily,
    ResizableImage.configure({ inline: true, allowBase64: true }),
    Link.configure({
      autolink: true,
      linkOnPaste: true,
      /** WebView 内默认打开外链不可靠；改由 Rust `open` 在系统浏览器中打开 */
      openOnClick: false,
      defaultProtocol: 'https',
      HTMLAttributes: {
        class: 'np-editor-link',
        target: '_blank',
        rel: 'noopener noreferrer nofollow'
      }
    }),
    /** 紧贴中文的 URL / 纯文本邮箱等：整段扫描加链接（内置 autolink 依赖空格触发） */
    LinkifyPlainText.configure({ defaultProtocol: 'https' }),
    Placeholder.configure({ placeholder: '开始输入…' }),
    SearchHighlight,
    FileAttachment
  ],
  content: props.modelValue?.trim() ? props.modelValue : '<p></p>',
  editorProps: {
    attributes: { class: 'rich-prose-mirror' },
    handleDOMEvents: {
      contextmenu(_view, event) {
        openBodyContextMenu(event as MouseEvent)
        return false
      },
      click(view, event) {
        const t = event.target as HTMLElement | null
        if (!t?.closest) return false
        const anchor = t.closest('a') as HTMLAnchorElement | null
        if (anchor && view.dom.contains(anchor)) {
          const raw = anchor.getAttribute('href')?.trim() || ''
          if (
            raw.startsWith('http://') ||
            raw.startsWith('https://') ||
            raw.startsWith('mailto:')
          ) {
            event.preventDefault()
            void invoke('open_external_url', { url: raw }).catch((err) => {
              window.alert('无法打开链接: ' + err)
            })
            return true
          }
        }
        const openBtn = t.closest('.file-attachment-open')
        const removeBtn = t.closest('.file-attachment-remove')
        if (!openBtn && !removeBtn) return false
        const root = t.closest('[data-file-attachment="1"]') as HTMLElement | null
        if (!root) return false
        const rel = root.getAttribute('data-relative-path')
        const np = notePathRef.value
        if (!rel || !np) return false
        event.preventDefault()
        if (removeBtn) {
          if (!window.confirm('确定删除此附件？磁盘上的文件也会被永久删除。')) return true
          void (async () => {
            try {
              await deleteNoteAttachment(np, rel)
              removeFileAttachmentNode(view, rel)
            } catch (err) {
              window.alert('删除附件失败: ' + err)
            }
          })()
          return true
        }
        void openNoteAttachment(np, rel).catch((err) => {
          window.alert('无法打开附件: ' + err)
        })
        return true
      }
    },
    handlePaste(_view, event) {
      if (props.plainTextNote) {
        const items = event.clipboardData?.items
        if (items) {
          for (let i = 0; i < items.length; i++) {
            if (items[i].type.startsWith('image/')) {
              event.preventDefault()
              window.alert('.txt 笔记仅支持纯文本。请新建或使用 .html 笔记以插入图片。')
              return true
            }
          }
        }
        return false
      }
      const cd = event.clipboardData
      if (!cd?.items) return false
      for (let i = 0; i < cd.items.length; i++) {
        const it = cd.items[i]
        if (it.kind === 'file' && it.type.startsWith('image/')) {
          event.preventDefault()
          const file = it.getAsFile()
          if (!file) return true
          void (async () => {
            try {
              const src = await compressClipboardImageFile(file)
              await insertPastedImageWithReasonableWidth(src)
            } catch {
              window.alert('无法处理剪贴板图片，请重试或换用较小图片。')
            }
          })()
          return true
        }
      }
      return false
    }
  },
  onUpdate: ({ editor: ed }) => {
    const html = ed.getHTML()
    scheduleModelEmit(html)
    scheduleHistoryFromEditor()
  },
  onTransaction: () => {
    scheduleHistoryFromEditor()
  }
})

watch(
  () => [props.notePath, props.modelValue] as const,
  async ([path, model], prev) => {
    flushPendingModelEmit()
    await nextTick()
    const ed = editor.value
    if (!ed || !path) return

    const next = model?.trim() ? model : '<p></p>'
    const prevPath = prev?.[0]
    const pathChanged = prev !== undefined && prevPath !== path

    if (prev === undefined || pathChanged) {
      if (ed.getHTML() !== next) {
        ed.commands.setContent(next, false)
      }
      lastEmittedHtml.value = ed.getHTML()
      emit('history', { canUndo: ed.can().undo(), canRedo: ed.can().redo() })
      return
    }

    const curHtml = ed.getHTML()
    // 父级 props 尚未跟上防抖 emit 时，不能用旧 HTML 覆盖当前编辑内容
    if (lastEmittedHtml.value !== null && curHtml === lastEmittedHtml.value && next !== curHtml) {
      return
    }
    if (lastEmittedHtml.value !== null && next === lastEmittedHtml.value) return
    if (curHtml === next) {
      lastEmittedHtml.value = next
      return
    }
    ed.commands.setContent(next, false)
    lastEmittedHtml.value = ed.getHTML()
    emit('history', { canUndo: ed.can().undo(), canRedo: ed.can().redo() })
  },
  { flush: 'post' }
)

onBeforeUnmount(() => {
  flushPendingModelEmit()
  unbindColorPanelOutside()
  unbindBodyCtxCloser()
  detachBodyContextMenu?.()
  detachBodyContextMenu = null
  editor.value?.destroy()
})

function onFontSizeChange(e: Event) {
  const v = (e.target as HTMLSelectElement).value
  if (!editor.value) return
  if (!v) editor.value.chain().focus().unsetFontSize().run()
  else editor.value.chain().focus().setFontSize(v).run()
}

function onFontFamilyChange(e: Event) {
  const t = e.target as HTMLSelectElement
  const id = t.value
  const ed = editor.value
  if (!ed) return
  if (ed.state.selection.empty) {
    window.alert('请先选中要设置字体的文字。')
    t.selectedIndex = 0
    return
  }
  if (!id) {
    ed.chain().focus().unsetFontFamily().run()
    return
  }
  ed.chain().focus().setFontFamily(editorFontStackById(id)).run()
}

/** 粘贴后按宽度上限写入初始 width，仍可用拖拽/工具栏继续调 */
async function insertPastedImageWithReasonableWidth(src: string) {
  const ed = editor.value
  if (!ed) return
  await new Promise<void>((resolve) => {
    const im = new window.Image()
    im.onload = () => {
      const nw = im.naturalWidth || 400
      const cap = 560
      const w = nw > cap ? cap : nw
      ed.chain()
        .focus()
        .insertContent({ type: 'image', attrs: { src, width: String(Math.max(48, Math.round(w))) } })
        .run()
      resolve()
    }
    im.onerror = () => {
      ed.chain().focus().insertContent({ type: 'image', attrs: { src } }).run()
      resolve()
    }
    im.src = src
  })
}

function scalePastedImageToolbar(factor: number) {
  const ed = editor.value
  if (!ed) return
  ed.chain().focus().run()
  const cmds = ed.commands as typeof ed.commands & {
    scaleSelectedImage: (f: number) => boolean
  }
  if (!cmds.scaleSelectedImage(factor)) {
    window.alert('请先单击选中要调整的图片，再使用缩小/放大。')
  }
}

function resetPastedImageToolbar() {
  const ed = editor.value
  if (!ed) return
  ed.chain().focus().run()
  const cmds = ed.commands as typeof ed.commands & {
    resetSelectedImageWidth: () => boolean
  }
  if (!cmds.resetSelectedImageWidth()) {
    window.alert('请先单击选中要调整的图片，再恢复原图宽度。')
  }
}

async function addAttachmentFromDisk() {
  if (props.plainTextNote) {
    window.alert('.txt 笔记不支持附件，请新建或使用 .html 笔记。')
    return
  }
  const ed = editor.value
  const np = notePathRef.value
  if (!ed || !np) return
  try {
    const selected = await open({
      multiple: false,
      title: '选择要添加的附件'
    })
    const path = typeof selected === 'string' ? selected : Array.isArray(selected) ? selected[0] : null
    if (!path) return
    const result = await copyAttachmentToNote(np, path)
    ed.chain()
      .focus()
      .insertFileAttachment({
        relativePath: result.relativePath,
        displayName: result.displayName
      })
      .run()
  } catch (e) {
    console.error(e)
    window.alert('添加附件失败: ' + e)
  }
}

/** 正文区右键菜单（含「新建笔记」，逻辑与侧栏主按钮一致） */
const bodyCanCutCopy = computed(() => {
  const ed = editor.value
  if (!ed) return false
  const { empty, from, to } = ed.state.selection
  return !empty && from < to
})

function ctxNewNote() {
  closeBodyContextMenu()
  requestPrimaryNewNote()
}

function ctxUndo() {
  closeBodyContextMenu()
  editor.value?.chain().focus().undo().run()
}

function ctxCut() {
  closeBodyContextMenu()
  editor.value?.commands.focus()
  document.execCommand('cut')
}

function ctxCopy() {
  closeBodyContextMenu()
  editor.value?.commands.focus()
  document.execCommand('copy')
}

function ctxPaste() {
  closeBodyContextMenu()
  editor.value?.commands.focus()
  document.execCommand('paste')
}

async function ctxPastePlain() {
  closeBodyContextMenu()
  const ed = editor.value
  if (!ed) return
  try {
    const text = await navigator.clipboard.readText()
    ed.chain().focus().insertContent(text).run()
  } catch {
    ed.chain().focus().run()
    document.execCommand('paste')
  }
}

function ctxSelectAll() {
  closeBodyContextMenu()
  editor.value?.chain().focus().selectAll().run()
}

let bodyCtxCloser: ((ev: MouseEvent) => void) | null = null

function bindBodyCtxCloser() {
  unbindBodyCtxCloser()
  nextTick(() => {
    bodyCtxCloser = (ev: MouseEvent) => {
      const menu = document.querySelector('.np-editor-ctx-menu')
      if (menu && menu.contains(ev.target as Node)) return
      closeBodyContextMenu()
      unbindBodyCtxCloser()
    }
    window.addEventListener('mousedown', bodyCtxCloser, true)
  })
}

function unbindBodyCtxCloser() {
  if (bodyCtxCloser) {
    window.removeEventListener('mousedown', bodyCtxCloser, true)
    bodyCtxCloser = null
  }
}

watch(
  [richBodyRef, () => editor.value],
  () => {
    nextTick(() => syncBodyContextMenuListeners())
  },
  { immediate: true, flush: 'post' }
)

watch(
  () => bodyCtxMenu.value.open,
  (open) => {
    if (open) bindBodyCtxCloser()
    else unbindBodyCtxCloser()
  }
)

defineExpose({
  getEditor: () => editor.value,
  getPlainText: () => editor.value?.getText({ blockSeparator: '\n' }) ?? '',
  flushPendingModelEmit
})
</script>

<template>
  <div class="rich-editor-root">
    <div class="rich-toolbar" v-if="editor">
      <div class="rich-toolbar-group">
        <button
          type="button"
          class="rich-tool"
          :class="{ active: editor.isActive('bold') }"
          title="加粗"
          @click="editor.chain().focus().toggleBold().run()"
        >
          <b>B</b>
        </button>
        <button
          type="button"
          class="rich-tool"
          :class="{ active: editor.isActive('italic') }"
          title="斜体"
          @click="editor.chain().focus().toggleItalic().run()"
        >
          <i>I</i>
        </button>
        <button
          type="button"
          class="rich-tool"
          :class="{ active: editor.isActive('underline') }"
          title="下划线"
          @click="editor.chain().focus().toggleUnderline().run()"
        >
          <u>U</u>
        </button>
      </div>
      <div class="rich-toolbar-divider" />
      <div class="rich-toolbar-group rich-color-wrap" ref="colorWrapRef">
        <label class="rich-label">颜色</label>
        <button
          type="button"
          class="rich-color-trigger"
          title="文字颜色：先应用到选区，再展开调色"
          :aria-expanded="colorPanelOpen"
          @click="onColorTriggerClick"
        >
          <span class="rich-color-swatch" :style="{ background: colorValue }" />
        </button>
        <div v-show="colorPanelOpen" class="rich-color-panel" @mousedown.stop>
          <div class="rich-color-panel-title">主色</div>
          <div class="rich-color-presets">
            <button
              v-for="hex in PRESET_TEXT_COLORS"
              :key="hex"
              type="button"
              class="rich-color-preset"
              :title="hex"
              :style="{ background: hex }"
              @click="applyPresetColor(hex)"
            />
          </div>
          <label class="rich-color-native-label">
            <span>自定义</span>
            <input type="color" class="rich-color-native" :value="colorValue" title="取色器" @input="onNativeColorInput" />
          </label>
        </div>
      </div>
      <div class="rich-toolbar-divider" />
      <div class="rich-toolbar-group">
        <label class="rich-label">字体</label>
        <select
          class="rich-select rich-select-font"
          title="字体（仅作用于选中文字；选「默认」清除内联字体）"
          @change="onFontFamilyChange"
        >
          <option value="">默认</option>
          <option v-for="f in EDITOR_FONT_OPTIONS" :key="f.id" :value="f.id">{{ f.label }}</option>
        </select>
      </div>
      <div class="rich-toolbar-divider" />
      <div class="rich-toolbar-group">
        <label class="rich-label">字号</label>
        <select class="rich-select" title="字号" @change="onFontSizeChange">
          <option value="">默认</option>
          <option v-for="s in fontSizes" :key="s" :value="s">{{ s }}</option>
        </select>
      </div>
      <template v-if="!plainTextNote">
        <div class="rich-toolbar-divider" />
        <div class="rich-toolbar-group">
          <button
            type="button"
            class="rich-tool rich-tool-attach"
            title="添加附件（文件保存在笔记同目录下的 .attachments 文件夹）"
            @click="addAttachmentFromDisk"
          >
            📎
          </button>
        </div>
        <div class="rich-toolbar-divider" />
        <div class="rich-toolbar-group rich-image-tools">
          <span class="rich-label">贴图</span>
          <button
            type="button"
            class="rich-tool rich-tool-compact"
            title="缩小选中图片（也可拖图片右下角调整）"
            @click="scalePastedImageToolbar(0.86)"
          >
            缩小
          </button>
          <button
            type="button"
            class="rich-tool rich-tool-compact"
            title="放大选中图片"
            @click="scalePastedImageToolbar(1.16)"
          >
            放大
          </button>
          <button
            type="button"
            class="rich-tool rich-tool-compact"
            title="清除固定宽度，按原图尺寸显示"
            @click="resetPastedImageToolbar"
          >
            原图
          </button>
        </div>
      </template>
    </div>
    <div class="rich-body" ref="richBodyRef">
      <editor-content v-if="editor" :editor="editor" />
    </div>

    <Teleport to="body">
      <ul
        v-if="bodyCtxMenu.open"
        class="np-ctx-menu np-editor-ctx-menu"
        role="menu"
        :style="{ left: bodyCtxMenu.x + 'px', top: bodyCtxMenu.y + 'px', minWidth: BODY_CTX_MENU_W + 'px' }"
        @contextmenu.prevent
      >
        <li role="menuitem" class="np-ctx-item" @click="ctxNewNote">新建笔记</li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li
          role="menuitem"
          class="np-ctx-item np-ctx-item--with-kbd"
          :class="{ 'np-ctx-item--disabled': !bodyCanUndo }"
          @click="ctxUndo"
        >
          <span>撤销</span>
          <kbd class="np-ctx-kbd">Ctrl+Z</kbd>
        </li>
        <li
          role="menuitem"
          class="np-ctx-item np-ctx-item--with-kbd"
          :class="{ 'np-ctx-item--disabled': !bodyCanCutCopy }"
          @click="ctxCut"
        >
          <span>剪切</span>
          <kbd class="np-ctx-kbd">Ctrl+X</kbd>
        </li>
        <li
          role="menuitem"
          class="np-ctx-item np-ctx-item--with-kbd"
          :class="{ 'np-ctx-item--disabled': !bodyCanCutCopy }"
          @click="ctxCopy"
        >
          <span>复制</span>
          <kbd class="np-ctx-kbd">Ctrl+C</kbd>
        </li>
        <li role="menuitem" class="np-ctx-item np-ctx-item--with-kbd" @click="ctxPaste">
          <span>粘贴</span>
          <kbd class="np-ctx-kbd">Ctrl+V</kbd>
        </li>
        <li role="menuitem" class="np-ctx-item np-ctx-item--with-kbd" @click="ctxPastePlain">
          <span>粘贴为纯文本</span>
          <kbd class="np-ctx-kbd">Ctrl+Shift+V</kbd>
        </li>
        <li role="menuitem" class="np-ctx-item np-ctx-item--with-kbd" @click="ctxSelectAll">
          <span>全选</span>
          <kbd class="np-ctx-kbd">Ctrl+A</kbd>
        </li>
      </ul>
    </Teleport>
  </div>
</template>

<style scoped>
.rich-editor-root {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--editor-bg);
}

.rich-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 8px 16px;
  border-bottom: 1px solid var(--border-color);
  background: var(--bg-secondary);
  flex-shrink: 0;
}

.rich-toolbar-group {
  display: flex;
  align-items: center;
  gap: 4px;
}

.rich-toolbar-divider {
  width: 1px;
  height: 22px;
  background: var(--border-color);
  margin: 0 4px;
}

.rich-label {
  font-size: 12px;
  color: var(--text-tertiary);
  margin-right: 4px;
}

.rich-tool {
  min-width: 32px;
  height: 32px;
  padding: 0 8px;
  border: 1px solid var(--border-color);
  border-radius: var(--radius-sm, 6px);
  background: var(--bg-tertiary);
  color: var(--text-primary);
  cursor: pointer;
  font-size: 14px;
  transition: background 0.15s, border-color 0.15s;
}

.rich-tool:hover {
  background: var(--hover-bg);
}

.rich-tool.active {
  background: var(--primary-light);
  border-color: var(--primary-color);
  color: var(--primary-color);
}

.rich-color-wrap {
  position: relative;
}

.rich-color-trigger {
  width: 36px;
  height: 28px;
  padding: 0;
  border: 1px solid var(--border-color);
  border-radius: 4px;
  cursor: pointer;
  background: var(--bg-tertiary);
  display: flex;
  align-items: center;
  justify-content: center;
}

.rich-color-trigger:hover {
  border-color: var(--text-tertiary);
}

.rich-color-swatch {
  width: 22px;
  height: 16px;
  border-radius: 3px;
  border: 1px solid rgba(0, 0, 0, 0.25);
  box-sizing: border-box;
}

.rich-color-panel {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  z-index: 100;
  min-width: 200px;
  padding: 10px 10px 8px;
  border-radius: 8px;
  border: 1px solid var(--border-color);
  background: var(--bg-secondary);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
}

.rich-color-panel-title {
  font-size: 11px;
  color: var(--text-tertiary);
  margin-bottom: 8px;
  letter-spacing: 0.02em;
}

.rich-color-presets {
  display: grid;
  grid-template-columns: repeat(7, 1fr);
  gap: 6px;
  margin-bottom: 10px;
}

.rich-color-preset {
  width: 100%;
  aspect-ratio: 1;
  max-height: 26px;
  padding: 0;
  border: 1px solid var(--border-color);
  border-radius: 4px;
  cursor: pointer;
  box-sizing: border-box;
}

.rich-color-preset:hover {
  outline: 2px solid var(--primary-color);
  outline-offset: 1px;
}

.rich-color-native-label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
  color: var(--text-secondary);
}

.rich-color-native {
  width: 48px;
  height: 28px;
  padding: 0;
  border: 1px solid var(--border-color);
  border-radius: 4px;
  cursor: pointer;
  background: transparent;
}

.rich-select {
  height: 32px;
  padding: 0 8px;
  border-radius: var(--radius-sm, 6px);
  border: 1px solid var(--border-color);
  background: var(--bg-tertiary);
  color: var(--text-primary);
  font-size: 13px;
  min-width: 88px;
}

.rich-select-font {
  min-width: 132px;
  max-width: 220px;
}

.rich-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 12px 16px 20px;
}

.rich-body :deep(.rich-prose-mirror) {
  outline: none;
  min-height: 280px;
  font-family: var(--app-font-family);
  font-size: 15px;
  line-height: 1.65;
  color: var(--text-primary);
  -webkit-font-smoothing: antialiased;
}

.rich-body :deep(.rich-prose-mirror p) {
  margin: 0.35em 0;
}

.rich-body :deep(.rich-prose-mirror img) {
  max-width: 100%;
  height: auto;
  vertical-align: middle;
  border-radius: 6px;
  margin: 4px 0;
  display: inline-block;
  box-sizing: border-box;
}

.rich-body :deep(.rich-prose-mirror img:hover) {
  outline: 1px solid rgba(88, 166, 255, 0.35);
  outline-offset: 2px;
}

.rich-image-tools .rich-tool-compact {
  min-width: auto;
  padding: 0 10px;
  font-size: 12px;
}

/* 占位符由 @tiptap/extension-placeholder 处理；勿用 float+::before 以免 WebView 下与正文叠排 */
</style>

<style>
/* 搜索装饰由 ProseMirror 挂在内容 DOM 上，需非 scoped */
.rich-body .rich-prose-mirror .search-hit {
  border-radius: 2px;
  background: rgba(250, 204, 21, 0.35);
  box-decoration-break: clone;
  -webkit-box-decoration-break: clone;
}
.rich-body .rich-prose-mirror .search-hit-current {
  border-radius: 2px;
  background: rgba(249, 115, 22, 0.45);
  outline: 1px solid rgba(249, 115, 22, 0.9);
  box-decoration-break: clone;
  -webkit-box-decoration-break: clone;
}

/* 自动链接：http(s) 与邮箱（mailto）区分颜色 */
.rich-body .rich-prose-mirror a.np-editor-link {
  text-decoration: underline;
  text-underline-offset: 2px;
  cursor: pointer;
  font-weight: 500;
}
.rich-body .rich-prose-mirror a.np-editor-link[href^='mailto:'] {
  color: var(--editor-link-mail);
}
.rich-body .rich-prose-mirror a.np-editor-link[href^='mailto:']:hover {
  color: var(--editor-link-mail-hover);
}
.rich-body .rich-prose-mirror a.np-editor-link:not([href^='mailto:']) {
  color: var(--editor-link-url);
}
.rich-body .rich-prose-mirror a.np-editor-link:not([href^='mailto:']):hover {
  color: var(--editor-link-url-hover);
}

.rich-body .rich-prose-mirror .file-attachment-node {
  display: flex;
  align-items: center;
  gap: 10px;
  margin: 8px 0;
  padding: 8px 12px;
  border: 1px solid var(--border-color, #333);
  border-radius: 8px;
  background: var(--bg-secondary, rgba(0, 0, 0, 0.2));
  max-width: 100%;
}

.rich-body .rich-prose-mirror .file-attachment-icon {
  flex-shrink: 0;
  font-size: 18px;
}

.rich-body .rich-prose-mirror .file-attachment-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 14px;
  color: var(--text-primary, #e6edf3);
}

.rich-body .rich-prose-mirror .file-attachment-open {
  flex-shrink: 0;
  padding: 4px 12px;
  font-size: 12px;
  border-radius: 6px;
  border: 1px solid var(--border-color, #444);
  background: var(--bg-tertiary, #2d333b);
  color: var(--text-primary, #e6edf3);
  cursor: pointer;
}

.rich-body .rich-prose-mirror .file-attachment-open:hover {
  border-color: var(--primary-color, #58a6ff);
  color: var(--primary-color, #58a6ff);
}

.rich-body .rich-prose-mirror .file-attachment-remove {
  flex-shrink: 0;
  padding: 4px 12px;
  font-size: 12px;
  border-radius: 6px;
  border: 1px solid rgba(239, 68, 68, 0.45);
  background: rgba(239, 68, 68, 0.12);
  color: #f87171;
  cursor: pointer;
}

.rich-body .rich-prose-mirror .file-attachment-remove:hover {
  border-color: #ef4444;
  background: rgba(239, 68, 68, 0.22);
  color: #fca5a5;
}
</style>
