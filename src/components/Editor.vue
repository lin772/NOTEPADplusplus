<script setup lang="ts">
import { computed, watch, ref, onMounted, onUnmounted, nextTick } from 'vue'
import { state, setNoteContent, saveNoteContent, registerEditorModelFlush, renameNote } from '../store'
import {
  searchText,
  formatJSON,
  minifyJSON,
  formatIndentation,
  getLineCount,
  detectFileType,
  type SearchMatch
} from '../utils/editor'
import { tipTapHtmlToPlainText } from '../utils/richText'
import { replacePlainRangeInEditor, plainOffsetToDocPos } from '../utils/tiptapPlainReplace'
import type { Editor } from '@tiptap/core'
import {
  snapshotInlineFormatsFromEditor,
  applyInlineFormatsToEditor,
  type FormatMarkSnapshot
} from '../utils/formatBrush'
import RichEditorPanel from './RichEditorPanel.vue'

const currentNote = computed(() => state.editor.currentNote)
const isDirty = computed(() => state.editor.isDirty)
const fileType = computed(() => (currentNote.value ? detectFileType(currentNote.value.name) : 'text'))

const noteTitleDraft = ref('')
const titleEditFocusedPath = ref<string | null>(null)

watch(
  currentNote,
  (n) => {
    noteTitleDraft.value = n?.name ?? ''
  },
  { immediate: true }
)

function onNoteTitleFocus() {
  titleEditFocusedPath.value = currentNote.value?.path ?? null
}

async function commitNoteTitleIfChanged() {
  const n = currentNote.value
  if (!n) return
  const trimmed = noteTitleDraft.value.trim()
  if (trimmed === n.name) return
  try {
    await renameNote(n.path, trimmed)
  } catch (e) {
    console.error(e)
    window.alert(String(e instanceof Error ? e.message : e))
    noteTitleDraft.value = n.name
  }
}

function onNoteTitleBlur() {
  const path = titleEditFocusedPath.value
  titleEditFocusedPath.value = null
  const n = currentNote.value
  if (!n || !path || n.path !== path) {
    if (n) noteTitleDraft.value = n.name
    return
  }
  void commitNoteTitleIfChanged()
}

function onNoteTitleKeydown(e: KeyboardEvent) {
  if (e.key === 'Enter') {
    e.preventDefault()
    ;(e.target as HTMLInputElement).blur()
  }
}
const plainTextNote = computed(() => currentNote.value?.path.toLowerCase().endsWith('.txt') ?? false)

const content = computed({
  get: () => state.editor.content,
  set: (value: string) => setNoteContent(value)
})

const richRef = ref<InstanceType<typeof RichEditorPanel> | null>(null)
const editorContainerRef = ref<HTMLDivElement | null>(null)

/** 格式刷：off | once（刷一次后退出）| multi（双击，可多次刷，Esc 或再点图标结束） */
type FormatBrushMode = 'off' | 'once' | 'multi'
const formatBrushMode = ref<FormatBrushMode>('off')
const formatBrushMarks = ref<FormatMarkSnapshot[] | null>(null)
/** 与当前选区一致则视为「源范围」或「刚刷完的范围」，不重复刷 */
const formatBrushSource = ref<{ from: number; to: number } | null>(null)

let brushClickTimer: ReturnType<typeof setTimeout> | null = null
let formatBrushApplyTimer: ReturnType<typeof setTimeout> | null = null
let detachFormatBrushSelectionListener: (() => void) | null = null

function clearFormatBrush() {
  if (brushClickTimer) {
    clearTimeout(brushClickTimer)
    brushClickTimer = null
  }
  if (formatBrushApplyTimer) {
    clearTimeout(formatBrushApplyTimer)
    formatBrushApplyTimer = null
  }
  formatBrushMode.value = 'off'
  formatBrushMarks.value = null
  formatBrushSource.value = null
}

function tryApplyFormatBrushToSelection() {
  const ed = richRef.value?.getEditor()
  if (!ed || formatBrushMode.value === 'off' || formatBrushMarks.value === null) return
  const marks = formatBrushMarks.value
  const sel = ed.state.selection
  if (sel.empty || sel.from >= sel.to) return
  const src = formatBrushSource.value
  if (src !== null && sel.from === src.from && sel.to === src.to) return
  if (!applyInlineFormatsToEditor(ed, marks)) return
  const after = ed.state.selection
  if (formatBrushMode.value === 'once') {
    clearFormatBrush()
  } else {
    formatBrushSource.value = { from: after.from, to: after.to }
  }
}

function onEditorSelectionUpdateForBrush() {
  if (formatBrushMode.value === 'off' || formatBrushMarks.value === null) return
  const ed = richRef.value?.getEditor()
  if (!ed) return
  const sel = ed.state.selection
  if (sel.empty || sel.from >= sel.to) return
  const src = formatBrushSource.value
  if (src !== null && sel.from === src.from && sel.to === src.to) return
  if (formatBrushApplyTimer) clearTimeout(formatBrushApplyTimer)
  formatBrushApplyTimer = setTimeout(() => {
    formatBrushApplyTimer = null
    tryApplyFormatBrushToSelection()
  }, 180)
}

function attachFormatBrushSelectionListener(ed: Editor | null) {
  if (detachFormatBrushSelectionListener) {
    detachFormatBrushSelectionListener()
    detachFormatBrushSelectionListener = null
  }
  if (!ed) return
  const handler = () => onEditorSelectionUpdateForBrush()
  ed.on('selectionUpdate', handler)
  detachFormatBrushSelectionListener = () => {
    ed.off('selectionUpdate', handler)
  }
}

watch(
  () => richRef.value?.getEditor() ?? null,
  (ed) => {
    attachFormatBrushSelectionListener(ed)
  },
  { flush: 'post' }
)

function tryActivateFormatBrush(multi: boolean) {
  const ed = richRef.value?.getEditor()
  if (!ed) return
  const snap = snapshotInlineFormatsFromEditor(ed)
  if (snap === null) {
    window.alert(
      '请先选中要复制格式的源文字（需包含至少一个文本字符），再点格式刷。\n\n提示：单击格式刷只应用一次；双击可连续刷多处。'
    )
    return
  }
  formatBrushMarks.value = snap
  const sel = ed.state.selection
  formatBrushSource.value = { from: sel.from, to: sel.to }
  formatBrushMode.value = multi ? 'multi' : 'once'
}

function onFormatBrushClick() {
  if (formatBrushMode.value !== 'off') {
    if (brushClickTimer) {
      clearTimeout(brushClickTimer)
      brushClickTimer = null
    }
    clearFormatBrush()
    return
  }
  if (brushClickTimer) clearTimeout(brushClickTimer)
  brushClickTimer = setTimeout(() => {
    brushClickTimer = null
    tryActivateFormatBrush(false)
  }, 280)
}

function onFormatBrushDblClick(e: MouseEvent) {
  e.preventDefault()
  if (brushClickTimer) {
    clearTimeout(brushClickTimer)
    brushClickTimer = null
  }
  if (formatBrushMode.value !== 'off') {
    clearFormatBrush()
    return
  }
  tryActivateFormatBrush(true)
}

const richHistory = ref({ canUndo: false, canRedo: false })
const canUndo = computed(() => richHistory.value.canUndo)
const canRedo = computed(() => richHistory.value.canRedo)

function onRichHistory(payload: { canUndo: boolean; canRedo: boolean }) {
  richHistory.value = payload
}

// 搜索功能
const showSearch = ref(false)
/** false：仅搜索（Ctrl+F）；true：显示替换行（Ctrl+H / 手动展开） */
const showReplaceSection = ref(false)
const searchQuery = ref('')
const searchReplaceText = ref('')
const caseSensitive = ref(false)
const searchMatches = ref<SearchMatch[]>([])
const currentMatchIndex = ref(-1)

/** 搜索打开时才走 ProseMirror 全文纯文本，避免大文档下每帧遍历文档树 */
const plainForSearch = computed(() => {
  if (showSearch.value) {
    const live = richRef.value?.getPlainText?.()
    if (live !== undefined && live !== null) return live
  }
  return tipTapHtmlToPlainText(content.value)
})

/** JSON / 缩进 等，与格式刷分离 */
const showToolsMenu = ref(false)
const toolsMenuRef = ref<HTMLElement | null>(null)
let toolsMenuOutsideBound = false

function unbindToolsMenuOutside() {
  if (!toolsMenuOutsideBound) return
  document.removeEventListener('mousedown', onToolsMenuDocMousedown, true)
  toolsMenuOutsideBound = false
}

function onToolsMenuDocMousedown(ev: MouseEvent) {
  const wrap = toolsMenuRef.value
  if (!wrap || wrap.contains(ev.target as Node)) return
  showToolsMenu.value = false
  unbindToolsMenuOutside()
}

watch(showToolsMenu, (open) => {
  if (open) {
    nextTick(() => {
      if (!toolsMenuOutsideBound) {
        document.addEventListener('mousedown', onToolsMenuDocMousedown, true)
        toolsMenuOutsideBound = true
      }
    })
  } else {
    unbindToolsMenuOutside()
  }
})

function toggleToolsMenu() {
  showToolsMenu.value = !showToolsMenu.value
}

const totalLines = computed(() => getLineCount(plainForSearch.value))

// ---------- 自动保存：防抖 1s + 两次保存间隔至少 5s；异步不阻塞输入 ----------
const AUTOSAVE_DEBOUNCE_MS = 1000
const AUTOSAVE_MIN_INTERVAL_MS = 5000

let autoSaveDebounce: ReturnType<typeof setTimeout> | null = null
let autoSaveThrottleRetry: ReturnType<typeof setTimeout> | null = null
let autoSavePeriodic: ReturnType<typeof setInterval> | null = null
let lastSuccessfulSaveAt = 0
let saveInFlight = false

function clearAutoSaveTimers() {
  if (autoSaveDebounce) clearTimeout(autoSaveDebounce)
  if (autoSaveThrottleRetry) clearTimeout(autoSaveThrottleRetry)
  if (autoSavePeriodic) clearInterval(autoSavePeriodic)
  autoSaveDebounce = null
  autoSaveThrottleRetry = null
  autoSavePeriodic = null
}

function scheduleDebouncedAutoSave() {
  if (autoSaveDebounce) clearTimeout(autoSaveDebounce)
  autoSaveDebounce = setTimeout(() => {
    autoSaveDebounce = null
    void flushAutoSave()
  }, AUTOSAVE_DEBOUNCE_MS)
}

function ensurePeriodicAutoSave() {
  if (autoSavePeriodic || !currentNote.value) return
  autoSavePeriodic = setInterval(() => {
    if (currentNote.value && state.editor.isDirty) void flushAutoSave()
  }, AUTOSAVE_MIN_INTERVAL_MS)
}

async function flushAutoSave() {
  const note = currentNote.value
  if (!note || !state.editor.isDirty) return

  const now = Date.now()
  if (lastSuccessfulSaveAt > 0 && now - lastSuccessfulSaveAt < AUTOSAVE_MIN_INTERVAL_MS) {
    if (autoSaveThrottleRetry) clearTimeout(autoSaveThrottleRetry)
    autoSaveThrottleRetry = setTimeout(() => {
      autoSaveThrottleRetry = null
      void flushAutoSave()
    }, AUTOSAVE_MIN_INTERVAL_MS - (now - lastSuccessfulSaveAt))
    return
  }

  if (saveInFlight) {
    if (autoSaveThrottleRetry) clearTimeout(autoSaveThrottleRetry)
    autoSaveThrottleRetry = setTimeout(() => {
      autoSaveThrottleRetry = null
      void flushAutoSave()
    }, 120)
    return
  }

  saveInFlight = true
  pullLatestHtmlFromEditor()
  const path = note.path
  const snapshot = state.editor.content
  try {
    await saveNoteContent(path, snapshot)
    lastSuccessfulSaveAt = Date.now()
  } catch (e) {
    console.error('[autosave] 保存失败', e)
  } finally {
    saveInFlight = false
  }
}

function onRichUpdate(html: string) {
  setNoteContent(html)
  scheduleDebouncedAutoSave()
  ensurePeriodicAutoSave()
}

/** 防抖 emit 窗口内首次输入：立即标脏并调度自动保存，无需每键写完整 HTML */
function onRichDirtyTouch() {
  state.editor.isDirty = true
  scheduleDebouncedAutoSave()
  ensurePeriodicAutoSave()
}

/** 保存前从 TipTap 拉最新 HTML，避免最后一次改动未进 state 导致丢格式 */
function pullLatestHtmlFromEditor() {
  const ed = richRef.value?.getEditor()
  if (!ed) return
  const html = ed.getHTML()
  if (html !== state.editor.content) {
    state.editor.content = html
  }
}

function undo() {
  richRef.value?.getEditor()?.chain().focus().undo().run()
}

function redo() {
  richRef.value?.getEditor()?.chain().focus().redo().run()
}

// 保存
async function handleSave() {
  if (!currentNote.value || !isDirty.value) return
  try {
    pullLatestHtmlFromEditor()
    await saveNoteContent(currentNote.value.path, state.editor.content)
    lastSuccessfulSaveAt = Date.now()
  } catch (error) {
    alert('保存失败: ' + error)
  }
}

function refreshSearchHighlights() {
  const ed = richRef.value?.getEditor()
  if (!ed || !currentNote.value) return
  if (!showSearch.value || !searchQuery.value.trim()) {
    ed.chain().clearSearchHighlight().run()
    return
  }
  const ranges: { from: number; to: number; current: boolean }[] = []
  for (let i = 0; i < searchMatches.value.length; i++) {
    const m = searchMatches.value[i]
    const from = plainOffsetToDocPos(ed, m.index)
    const to = plainOffsetToDocPos(ed, m.index + m.length)
    if (from === null || to === null) continue
    ranges.push({ from, to, current: i === currentMatchIndex.value })
  }
  ed.chain().setSearchHighlightRanges(ranges).run()
}

// 搜索功能
function performSearch() {
  if (!searchQuery.value) {
    searchMatches.value = []
    currentMatchIndex.value = -1
    nextTick(() => refreshSearchHighlights())
    return
  }
  
  searchMatches.value = searchText(plainForSearch.value, searchQuery.value, caseSensitive.value)
  currentMatchIndex.value = searchMatches.value.length > 0 ? 0 : -1
  
  nextTick(() => {
    refreshSearchHighlights()
  if (currentMatchIndex.value >= 0) {
    scrollToMatch(currentMatchIndex.value)
  }
  })
}

// 导航到下一个匹配（与上一个匹配成对：索引对长度取模，支持循环）
function nextMatch() {
  if (searchMatches.value.length === 0) return
  currentMatchIndex.value = (currentMatchIndex.value + 1) % searchMatches.value.length
  nextTick(() => scrollToMatch(currentMatchIndex.value))
}

// 导航到上一个匹配
function prevMatch() {
  if (searchMatches.value.length === 0) return
  currentMatchIndex.value = (currentMatchIndex.value - 1 + searchMatches.value.length) % searchMatches.value.length
  nextTick(() => scrollToMatch(currentMatchIndex.value))
}

/** 回车：先结束搜索框防抖并同步结果，再上一项/下一项，避免「有关键词但尚未跑完搜索」时回车无效 */
function onFindSearchEnter(e: KeyboardEvent) {
  e.preventDefault()
  if (searchInputDebounce) {
    clearTimeout(searchInputDebounce)
    searchInputDebounce = null
    if (searchQuery.value.trim()) {
      performSearch()
    } else {
      searchMatches.value = []
      currentMatchIndex.value = -1
      nextTick(() => refreshSearchHighlights())
      return
    }
  }
  if (e.shiftKey) {
    prevMatch()
  } else {
    nextMatch()
  }
}

// 滚动到指定匹配
function scrollToMatch(index: number) {
  const match = searchMatches.value[index]
  if (!match) return
  const ed = richRef.value?.getEditor()
  if (!ed) return
  const from = plainOffsetToDocPos(ed, match.index)
  const to = plainOffsetToDocPos(ed, match.index + match.length)
  if (from === null || to === null) {
    ed.chain().focus().run()
    return
  }
  ed.chain().focus().setTextSelection({ from, to }).scrollIntoView().run()
}

// 替换当前匹配（.txt / .html 均走 TipTap，保留未匹配区域的格式）
function replaceCurrent() {
  if (currentMatchIndex.value < 0 || !searchMatches.value.length) return
  const match = searchMatches.value[currentMatchIndex.value]
  const ed = richRef.value?.getEditor()
  if (!ed) return
  if (!replacePlainRangeInEditor(ed, match.index, match.index + match.length, searchReplaceText.value)) {
    window.alert('替换失败：无法在文档中定位该处纯文本（可能因图片/结构与搜索串不一致）。')
    return
  }
  pullLatestHtmlFromEditor()
  performSearch()
  state.editor.isDirty = true
}

// 替换所有
function replaceAll() {
  if (!searchQuery.value) return
  const ed = richRef.value?.getEditor()
  if (!ed) return
  const plain = plainForSearch.value
  const all = searchText(plain, searchQuery.value, caseSensitive.value)
  if (!all.length) return
  const sorted = [...all].sort((a, b) => b.index - a.index)
  for (const m of sorted) {
    replacePlainRangeInEditor(ed, m.index, m.index + m.length, searchReplaceText.value)
  }
  pullLatestHtmlFromEditor()
  performSearch()
  state.editor.isDirty = true
}

// 格式化 JSON
function formatJSONContent() {
  try {
    content.value = formatJSON(content.value)
    state.editor.isDirty = true
    showToolsMenu.value = false
  } catch (error) {
    alert('JSON 格式错误: ' + error)
  }
}

// 压缩 JSON
function minifyJSONContent() {
  try {
    content.value = minifyJSON(content.value)
    state.editor.isDirty = true
    showToolsMenu.value = false
  } catch (error) {
    alert('JSON 格式错误: ' + error)
  }
}

// 格式化缩进（仅对 HTML 源码 / 文本类内容尝试；富文本下可能破坏结构，已限制）
function formatIndent() {
  if (fileType.value === 'html') {
    window.alert('富文本模式下请使用工具栏设置格式；「格式化缩进」不适用。')
    showToolsMenu.value = false
    return
  }
  content.value = formatIndentation(content.value, true, 2)
  state.editor.isDirty = true
  showToolsMenu.value = false
}

// 全屏切换
function toggleFullscreen() {
  if (!document.fullscreenElement) {
    document.documentElement.requestFullscreen()
  } else {
    document.exitFullscreen()
  }
}

// 关闭搜索
function closeSearch() {
  richRef.value?.getEditor()?.chain().clearSearchHighlight().run()
  showSearch.value = false
  showReplaceSection.value = false
  searchQuery.value = ''
  searchReplaceText.value = ''
  searchMatches.value = []
  currentMatchIndex.value = -1
}

/** 仅搜索（Ctrl+F、工具栏放大镜） */
function openFindPanel() {
  if (!currentNote.value) return
  showReplaceSection.value = false
  showSearch.value = true
  nextTick(() => {
    document.getElementById('search-input')?.focus()
    refreshSearchHighlights()
  })
}

/** 搜索 + 替换（Ctrl+H） */
function openReplacePanel() {
  if (!currentNote.value) return
  showReplaceSection.value = true
  showSearch.value = true
  nextTick(() => {
    document.getElementById('replace-input')?.focus()
    refreshSearchHighlights()
  })
}

function expandReplaceFromFindOnly() {
  showReplaceSection.value = true
  nextTick(() => document.getElementById('replace-input')?.focus())
}

// 监听搜索输入（防抖，减轻大文档下频繁全量搜索）
let searchInputDebounce: ReturnType<typeof setTimeout> | null = null
watch(searchQuery, () => {
  if (searchInputDebounce) clearTimeout(searchInputDebounce)
  searchInputDebounce = setTimeout(() => {
    searchInputDebounce = null
  if (searchQuery.value) {
    performSearch()
  } else {
    searchMatches.value = []
    currentMatchIndex.value = -1
      nextTick(() => refreshSearchHighlights())
  }
  }, 220)
})

// 监听当前笔记变化
watch(currentNote, (newNote) => {
  clearAutoSaveTimers()
  lastSuccessfulSaveAt = 0
  clearFormatBrush()
  showToolsMenu.value = false
  if (newNote) {
    searchMatches.value = []
    currentMatchIndex.value = -1
    nextTick(() => refreshSearchHighlights())
  } else {
    nextTick(() => refreshSearchHighlights())
  }
}, { immediate: true })

watch(
  () =>
    [showSearch.value, searchQuery.value, searchMatches.value, currentMatchIndex.value, content.value] as const,
  () => {
    nextTick(() => refreshSearchHighlights())
  }
)

function shouldHandleFindReplaceShortcut(e: KeyboardEvent): boolean {
  if (!currentNote.value) return false
  const t = e.target as HTMLElement | null
  if (!t) return true
  if (t.closest('.editor-wrapper')) return true
  return false
}

function handleKeydownGlobal(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault()
    void handleSave()
    return
  }
  if (!shouldHandleFindReplaceShortcut(e)) return

  const key = e.key.toLowerCase()
  if ((e.ctrlKey || e.metaKey) && key === 'f') {
    e.preventDefault()
    openFindPanel()
    return
  }
  if ((e.ctrlKey || e.metaKey) && key === 'h') {
    e.preventDefault()
    openReplacePanel()
    return
  }
  if (key === 'escape') {
    if (formatBrushMode.value !== 'off') {
      e.preventDefault()
      clearFormatBrush()
      return
    }
    if (showSearch.value) {
      e.preventDefault()
      closeSearch()
    }
  }
}

function flushRichEditorModel() {
  richRef.value?.flushPendingModelEmit?.()
}

onMounted(() => {
  registerEditorModelFlush(flushRichEditorModel)
  document.addEventListener('keydown', handleKeydownGlobal)
})
  
  onUnmounted(() => {
  flushRichEditorModel()
  registerEditorModelFlush(null)
  if (searchInputDebounce) {
    clearTimeout(searchInputDebounce)
    searchInputDebounce = null
  }
  clearAutoSaveTimers()
  clearFormatBrush()
  if (detachFormatBrushSelectionListener) {
    detachFormatBrushSelectionListener()
    detachFormatBrushSelectionListener = null
  }
  unbindToolsMenuOutside()
    document.removeEventListener('keydown', handleKeydownGlobal)
})
</script>

<template>
  <main class="editor-wrapper">
    <!-- 顶部工具栏 -->
    <header class="editor-toolbar">
      <div class="toolbar-left">
        <div v-if="currentNote" class="document-title-row">
          <input
            type="text"
            class="document-title-input"
            v-model="noteTitleDraft"
            spellcheck="false"
            title="编辑笔记名称，回车或失焦保存"
            @focus="onNoteTitleFocus"
            @blur="onNoteTitleBlur"
            @keydown="onNoteTitleKeydown"
          />
          <span v-if="isDirty" class="unsaved-indicator" title="有未保存的更改">●</span>
        </div>
        <h1 class="document-title placeholder" v-else>未选择笔记</h1>
      </div>
      
      <div class="toolbar-right">
        <!-- 搜索/替换 -->
        <div v-if="showSearch" class="search-panel">
          <div class="search-row">
            <input
              id="search-input"
              v-model="searchQuery"
              type="text"
              class="search-input"
              placeholder="搜索..."
              @keydown.enter="onFindSearchEnter"
            />
            <span class="search-count" v-if="searchMatches.length">
              {{ currentMatchIndex + 1 }} / {{ searchMatches.length }}
            </span>
            <button class="btn-icon" @click="prevMatch" :disabled="!searchMatches.length" title="上一个">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polyline points="18 15 12 9 6 15"></polyline>
              </svg>
            </button>
            <button class="btn-icon" @click="nextMatch" :disabled="!searchMatches.length" title="下一个">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <polyline points="6 9 12 15 18 9"></polyline>
              </svg>
            </button>
            <button class="btn-icon" @click="closeSearch" title="关闭">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <line x1="18" y1="6" x2="6" y2="18"></line>
                <line x1="6" y1="6" x2="18" y2="18"></line>
              </svg>
            </button>
          </div>
          <div v-if="!showReplaceSection" class="search-row search-row-compact">
            <button type="button" class="btn-text search-open-replace" @click="expandReplaceFromFindOnly">
              打开替换栏 (Ctrl+H)
            </button>
          </div>
          <div v-if="showReplaceSection" class="search-row">
            <input
              id="replace-input"
              v-model="searchReplaceText"
              type="text"
              class="search-input"
              placeholder="替换为..."
              @keydown.enter="replaceCurrent"
            />
            <button class="btn-text" @click="replaceCurrent" :disabled="!searchMatches.length">替换</button>
            <button class="btn-text" @click="replaceAll" :disabled="!searchQuery">全部替换</button>
          </div>
          <div class="search-options">
            <label class="checkbox-label">
              <input type="checkbox" v-model="caseSensitive" @change="performSearch">
              区分大小写
            </label>
          </div>
        </div>
        
        <template v-else>
          <div class="action-group">
            <button 
              class="btn-tool" 
              title="撤销 (Ctrl+Z)"
              :disabled="!canUndo"
              @click="undo"
            >
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M3 7v6h6"></path>
                <path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13"></path>
              </svg>
            </button>
            <button 
              class="btn-tool" 
              title="重做 (Ctrl+Shift+Z)"
              :disabled="!canRedo"
              @click="redo"
            >
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M21 7v6h-6"></path>
                <path d="M3 17a9 9 0 0 1 9-9 9 9 0 0 1 6 2.3L21 13"></path>
              </svg>
            </button>
          </div>
          
          <div class="divider-vertical"></div>
          
          <div class="action-group">
            <button class="btn-tool" title="搜索 (Ctrl+F)" @click="openFindPanel">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <circle cx="11" cy="11" r="8"></circle>
                <path d="m21 21-4.35-4.35"></path>
              </svg>
            </button>
            
            <!-- 格式刷（Word 习惯：单击刷一次，双击连续刷，再点图标或 Esc 结束） -->
            <button
              type="button"
              class="btn-tool btn-format-brush"
              :class="{ active: formatBrushMode !== 'off' }"
              :disabled="!currentNote"
              title="格式刷：先选中源文字，再单击（刷一次）或双击（连续刷）。激活中再点此按钮或按 Esc 取消。"
              @click="onFormatBrushClick"
              @dblclick="onFormatBrushDblClick"
            >
              <svg
                class="icon-format-brush"
                width="18"
                height="18"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <rect x="3" y="3" width="14" height="7" rx="1.5" ry="1.5" transform="rotate(-8 10 6.5)" />
                <path d="M8 10v9" />
                <path d="M5 19h6" />
              </svg>
            </button>

            <div class="tools-menu-wrapper" ref="toolsMenuRef">
              <button
                type="button"
                class="btn-tool"
                :disabled="!currentNote"
                title="更多工具：格式化 JSON、压缩、缩进等"
                @click="toggleToolsMenu"
              >
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <circle cx="5" cy="12" r="1.5" fill="currentColor" stroke="none" />
                  <circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none" />
                  <circle cx="19" cy="12" r="1.5" fill="currentColor" stroke="none" />
                </svg>
              </button>
              <div v-if="showToolsMenu" class="format-dropdown tools-dropdown" @mousedown.stop>
                <div class="tools-dropdown-hint">代码与纯文本</div>
                <button v-if="fileType === 'json'" type="button" @click="formatJSONContent">
                  <span>✨</span> 格式化 JSON
                </button>
                <button v-if="fileType === 'json'" type="button" @click="minifyJSONContent">
                  <span>📦</span> 压缩 JSON
                </button>
                <button v-if="fileType !== 'html'" type="button" @click="formatIndent">
                  <span>📐</span> 格式化缩进
                </button>
                <p v-if="fileType === 'html'" class="tools-dropdown-empty">当前为富文本，无 JSON/缩进工具</p>
              </div>
            </div>
            
            <button class="btn-tool" title="全屏" @click="toggleFullscreen">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M8 3H5a2 2 0 0 0-2 2v3m18 0V5a2 2 0 0 0-2-2h-3m0 18h3a2 2 0 0 0 2-2v-3M3 16v3a2 2 0 0 0 2 2h3"></path>
              </svg>
            </button>
          </div>
          
          <button 
            class="btn-save" 
            :class="{ 'has-changes': isDirty }"
            @click="handleSave"
            :disabled="!isDirty"
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"></path>
              <polyline points="17 21 17 13 7 13 7 21"></polyline>
              <polyline points="7 3 7 8 15 8"></polyline>
            </svg>
            <span>{{ isDirty ? '保存' : '已保存' }}</span>
          </button>
        </template>
      </div>
    </header>

    <!-- 编辑器内容区 -->
    <div
      class="editor-content"
      ref="editorContainerRef"
      :class="{ 'format-brush-active': formatBrushMode !== 'off' && currentNote }"
    >
      <div v-if="!currentNote" class="empty-editor">
        <div class="empty-illustration">
          <svg width="120" height="120" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path>
            <polyline points="14 2 14 8 20 8"></polyline>
            <line x1="16" y1="13" x2="8" y2="13"></line>
            <line x1="16" y1="17" x2="8" y2="17"></line>
            <polyline points="10 9 9 9 8 9"></polyline>
          </svg>
          <h2>选择或创建笔记</h2>
          <p>从左侧选择一个笔记开始编辑，或点击"新建"按钮创建新笔记</p>
          <div class="keyboard-shortcuts">
            <div class="shortcut"><kbd>Ctrl</kbd> + <kbd>S</kbd><span>保存</span></div>
            <div class="shortcut"><kbd>Ctrl</kbd> + <kbd>F</kbd><span>搜索</span></div>
            <div class="shortcut"><kbd>Ctrl</kbd> + <kbd>H</kbd><span>替换</span></div>
            <div class="shortcut"><kbd>Ctrl</kbd> + <kbd>Z</kbd><span>撤销</span></div>
          </div>
        </div>
      </div>
      
      <template v-else>
        <div class="rich-editor-host">
          <RichEditorPanel
            ref="richRef"
            :model-value="content"
            :note-path="currentNote?.path ?? ''"
            :plain-text-note="plainTextNote"
            @dirty-touch="onRichDirtyTouch"
            @update:model-value="onRichUpdate"
            @history="onRichHistory"
          />
        </div>
        
        <!-- 状态栏 -->
        <div class="status-bar">
          <div class="status-left">
            <span>行 {{ totalLines.toLocaleString() }}</span>
            <span class="divider">|</span>
            <span>字符 {{ plainForSearch.length.toLocaleString() }}</span>
          </div>
          <div class="status-right">
            <span v-if="fileType === 'json'">JSON</span>
            <span v-else-if="fileType === 'code'">代码</span>
            <span v-else-if="fileType === 'html'">富文本</span>
            <span v-else>纯文本</span>
            <span class="divider">|</span>
            <span>UTF-8</span>
          </div>
        </div>
      </template>
    </div>
  </main>
</template>

<style scoped>
/* ========================================
   编辑器 - 精致现代风格
   ======================================== */

.editor-wrapper {
  flex: 1;
  min-height: 0;
  width: 100%;
  display: flex;
  flex-direction: column;
  background: var(--editor-bg);
  overflow: hidden;
  position: relative;
}

/* ========================================
   工具栏
   ======================================== */

.editor-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 20px;
  background: var(--toolbar-bg);
  border-bottom: 1px solid var(--border-color);
  min-height: 52px;
  gap: 16px;
  flex-shrink: 0;
}

.toolbar-left {
  flex-shrink: 0;
}

.toolbar-right {
  display: flex;
  align-items: center;
  gap: 12px;
  flex: 1;
  justify-content: flex-end;
}

/* 文档标题 */
.document-title-row {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  flex: 0 1 auto;
  max-width: min(100%, 520px);
}

.document-title-input {
  flex: 1;
  min-width: 0;
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
  letter-spacing: -0.2px;
  border: none;
  background: transparent;
  padding: 2px 6px;
  border-radius: var(--radius-sm, 4px);
  outline: none;
}

.document-title-input:focus {
  background: var(--bg-tertiary, rgba(0, 0, 0, 0.06));
  box-shadow: 0 0 0 1px var(--primary-color);
}

.document-title {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
  letter-spacing: -0.2px;
}

.document-title.placeholder {
  color: var(--text-secondary);
  font-weight: 400;
}

/* 未保存指示器 */
.unsaved-indicator {
  color: var(--primary-color);
  font-size: 10px;
  animation: pulse 2s ease-in-out infinite;
  filter: drop-shadow(0 0 4px var(--primary-glow));
}

/* 大文件徽章 */
.large-file-badge {
  font-size: 10px;
  padding: 3px 8px;
  background: linear-gradient(135deg, rgba(245, 158, 11, 0.15), rgba(245, 158, 11, 0.25));
  color: #f59e0b;
  border-radius: var(--radius-full);
  font-weight: 600;
  border: 1px solid rgba(245, 158, 11, 0.3);
}

/* ========================================
   搜索面板
   ======================================== */

.search-panel {
  display: flex;
  flex-direction: column;
  gap: 8px;
  background: var(--bg-secondary);
  padding: 12px 16px;
  border-radius: var(--radius-lg);
  border: 1px solid var(--border-color);
  box-shadow: var(--shadow-md);
  animation: slideDown 0.2s ease;
}

.search-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.search-row-compact {
  margin-top: -4px;
}

.search-open-replace {
  font-size: 12px;
  padding: 2px 0;
}

.search-input {
  width: 220px;
  padding: 8px 12px;
  background: var(--input-bg);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-md);
  font-size: 13px;
  color: var(--text-primary);
  outline: none;
  transition: all var(--transition-fast);
}

.search-input:hover {
  border-color: var(--text-tertiary);
}

.search-input:focus {
  border-color: var(--primary-color);
  box-shadow: 0 0 0 3px var(--primary-light);
}

.search-input::placeholder {
  color: var(--text-placeholder);
}

.search-count {
  font-size: 12px;
  font-weight: 600;
  color: var(--primary-color);
  min-width: 60px;
  text-align: center;
  padding: 4px 8px;
  background: var(--primary-light);
  border-radius: var(--radius-md);
}

.search-options {
  display: flex;
  gap: 16px;
}

.checkbox-label {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
  transition: color var(--transition-fast);
  user-select: none;
}

.checkbox-label:hover {
  color: var(--text-primary);
}

.checkbox-label input {
  cursor: pointer;
  width: 14px;
  height: 14px;
  accent-color: var(--primary-color);
}

/* ========================================
   按钮样式
   ======================================== */

.action-group {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  background: var(--bg-secondary);
  border-radius: var(--radius-lg);
  border: 1px solid var(--border-color);
}

.btn-tool {
  width: 34px;
  height: 34px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  border: none;
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  cursor: pointer;
  transition: all var(--transition-fast);
  position: relative;
  overflow: hidden;
}

.btn-tool::before {
  content: '';
  position: absolute;
  inset: 0;
  background: var(--hover-bg);
  opacity: 0;
  transition: opacity var(--transition-fast);
  border-radius: var(--radius-md);
}

.btn-tool:hover:not(:disabled) {
  color: var(--text-primary);
}

.btn-tool:hover:not(:disabled)::before {
  opacity: 1;
}

.btn-tool:active:not(:disabled) {
  transform: scale(0.95);
}

.btn-tool:disabled {
  opacity: 0.35;
  cursor: not-allowed;
}

.btn-tool svg {
  position: relative;
  z-index: 1;
  transition: transform var(--transition-fast);
}

.btn-tool:hover:not(:disabled) svg {
  transform: scale(1.1);
}

/* 小图标按钮 */
.btn-icon {
  width: 28px;
  height: 28px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--text-secondary);
  cursor: pointer;
  transition: all var(--transition-fast);
}

.btn-icon:hover:not(:disabled) {
  background: var(--hover-bg);
  color: var(--text-primary);
  transform: scale(1.1);
}

.btn-icon:active:not(:disabled) {
  transform: scale(0.95);
}

.btn-icon:disabled {
  opacity: 0.35;
  cursor: not-allowed;
}

/* 文字按钮 */
.btn-text {
  padding: 6px 14px;
  background: var(--bg-tertiary);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  transition: all var(--transition-fast);
}

.btn-text:hover:not(:disabled) {
  background: var(--hover-bg);
  color: var(--text-primary);
  border-color: var(--text-tertiary);
  transform: translateY(-1px);
}

.btn-text:active:not(:disabled) {
  transform: translateY(0);
}

.btn-text:disabled {
  opacity: 0.35;
  cursor: not-allowed;
}

/* 分隔线 */
.divider-vertical {
  width: 1px;
  height: 24px;
  background: linear-gradient(to bottom, transparent, var(--border-color), transparent);
  margin: 0 4px;
}

/* 保存按钮 */
.btn-save {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 18px;
  background: var(--bg-tertiary);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  transition: all var(--transition-fast);
  position: relative;
  overflow: hidden;
}

.btn-save:hover:not(:disabled) {
  background: var(--hover-bg);
  border-color: var(--text-tertiary);
}

.btn-save.has-changes {
  background: linear-gradient(135deg, var(--primary-color) 0%, var(--primary-hover) 100%);
  border-color: transparent;
  color: white;
  box-shadow: 0 2px 8px rgba(59, 130, 246, 0.3);
}

.btn-save.has-changes:hover {
  box-shadow: 0 4px 16px rgba(59, 130, 246, 0.4);
  transform: translateY(-1px);
}

.btn-save.has-changes svg {
  animation: pulse 2s ease-in-out infinite;
}

.btn-save:disabled {
  opacity: 0.6;
  cursor: default;
}

/* ========================================
   格式刷与「更多工具」菜单
   ======================================== */

.tools-menu-wrapper {
  position: relative;
}

.btn-format-brush.active {
  background: var(--primary-light);
  box-shadow: inset 0 0 0 1px var(--primary-color);
  color: var(--primary-color);
}

.editor-content.format-brush-active .rich-editor-host {
  outline: 2px dashed var(--primary-color);
  outline-offset: -2px;
}

.tools-dropdown-hint {
  padding: 6px 14px 4px;
  font-size: 11px;
  color: var(--text-tertiary);
  letter-spacing: 0.02em;
}

.tools-dropdown-empty {
  margin: 0;
  padding: 10px 14px;
  font-size: 12px;
  color: var(--text-tertiary);
  line-height: 1.45;
}

.format-dropdown {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  background: var(--bg-secondary);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-lg);
  padding: 6px;
  min-width: 180px;
  box-shadow: var(--shadow-lg);
  z-index: 100;
  animation: scaleIn 0.2s ease;
  transform-origin: top right;
}

.format-dropdown::before {
  content: '';
  position: absolute;
  top: -6px;
  right: 12px;
  width: 12px;
  height: 12px;
  background: var(--bg-secondary);
  border-left: 1px solid var(--border-color);
  border-top: 1px solid var(--border-color);
  transform: rotate(45deg);
}

.format-dropdown button {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  background: transparent;
  border: none;
  border-radius: var(--radius-md);
  color: var(--text-primary);
  font-size: 13px;
  font-weight: 500;
  text-align: left;
  cursor: pointer;
  transition: all var(--transition-fast);
}

.format-dropdown button:hover {
  background: var(--hover-bg);
  transform: translateX(4px);
}

.format-dropdown button span {
  font-size: 16px;
  filter: drop-shadow(0 2px 2px rgba(0, 0, 0, 0.1));
}

/* ========================================
   编辑器内容区
   ======================================== */

.editor-content {
  flex: 1;
  overflow: hidden;
  position: relative;
  display: flex;
  flex-direction: column;
}

.rich-editor-host {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

/* 空编辑器状态 */
.empty-editor {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 48px;
  background: linear-gradient(180deg, var(--editor-bg) 0%, var(--bg-secondary) 100%);
}

.empty-illustration {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  color: var(--text-secondary);
  animation: fadeIn 0.6s ease, slideUp 0.6s ease;
}

.empty-illustration svg {
  margin-bottom: 28px;
  opacity: 0.4;
  filter: drop-shadow(0 4px 8px rgba(0, 0, 0, 0.1));
  transition: all var(--transition-normal);
}

.empty-illustration:hover svg {
  opacity: 0.6;
  transform: scale(1.05) translateY(-4px);
}

.empty-illustration h2 {
  font-size: 22px;
  font-weight: 700;
  color: var(--text-primary);
  margin: 0 0 10px;
  letter-spacing: -0.3px;
}

.empty-illustration p {
  font-size: 14px;
  color: var(--text-secondary);
  margin: 0 0 32px;
  max-width: 380px;
  line-height: 1.6;
}

/* 快捷键提示 */
.keyboard-shortcuts {
  display: flex;
  gap: 20px;
  flex-wrap: wrap;
  justify-content: center;
}

.shortcut {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--text-tertiary);
  transition: color var(--transition-fast);
}

.shortcut:hover {
  color: var(--text-secondary);
}

kbd {
  padding: 4px 8px;
  background: var(--bg-tertiary);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-sm);
  border-bottom-width: 2px;
  font-family: var(--app-font-family);
  font-size: 11px;
  font-weight: 600;
  color: var(--text-secondary);
  transition: all var(--transition-fast);
}

.shortcut:hover kbd {
  background: var(--hover-bg);
  border-color: var(--text-tertiary);
  color: var(--text-primary);
  transform: translateY(-1px);
}

/* ========================================
   大文件提示
   ======================================== */

.large-file-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 20px;
  background: linear-gradient(90deg, rgba(245, 158, 11, 0.08), rgba(245, 158, 11, 0.15));
  border-bottom: 1px solid var(--border-color);
  font-size: 12px;
  color: #f59e0b;
  font-weight: 500;
  animation: slideDown 0.3s ease;
}

.large-file-notice span:first-child {
  display: flex;
  align-items: center;
  gap: 8px;
}

/* ========================================
   编辑器带行号布局
   ======================================== */

.editor-with-line-numbers {
  flex: 1;
  display: flex;
  min-height: 0;
  overflow: hidden;
  background: var(--editor-bg);
}

/* 行号 */
.line-numbers {
  width: 64px;
  flex-shrink: 0;
  min-height: 0;
  align-self: stretch;
  background: var(--bg-secondary);
  border-right: 1px solid var(--border-color);
  overflow: hidden;
  padding: 20px 0;
  text-align: right;
  user-select: none;
}

.line-number {
  padding: 0 14px;
  font-family: var(--app-font-family);
  font-size: 14px;
  line-height: 24px;
  color: var(--text-tertiary);
  transition: all var(--transition-fast);
}

.line-number:hover {
  color: var(--text-secondary);
}

.line-number.current {
  color: var(--primary-color);
  font-weight: 600;
  background: var(--primary-light);
}

/* 编辑器主体：滚动只发生在 textarea 上，避免父级滚动与高亮层 absolute 错位 */
.editor-main {
  flex: 1;
  min-height: 0;
  position: relative;
  overflow: hidden;
  background: var(--editor-bg);
}

/* ========================================
   高亮层
   ======================================== */

.highlight-layer {
  position: absolute;
  inset: 0;
  padding: 20px 28px;
  box-sizing: border-box;
  overflow: hidden;
  pointer-events: none;
  white-space: pre-wrap;
  word-wrap: break-word;
  word-break: break-word;
  font-family: var(--app-font-family);
  font-size: 14px;
  line-height: 24px;
  letter-spacing: normal;
  color: var(--text-primary);
  z-index: 1;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  text-rendering: geometricPrecision;
}

/* ========================================
   编辑器文本区
   ======================================== */

.editor-textarea {
  position: absolute;
  inset: 0;
  z-index: 2;
  width: 100%;
  height: 100%;
  margin: 0;
  box-sizing: border-box;
  padding: 20px 28px;
  background: transparent;
  border: none;
  outline: none;
  font-family: var(--app-font-family);
  font-size: 14px;
  line-height: 24px;
  letter-spacing: normal;
  /* 仅由下层高亮层绘制文字，避免与 textarea 正文叠字、残影、发糊 */
  color: transparent;
  -webkit-text-fill-color: transparent;
  resize: none;
  overflow-y: auto;
  overflow-x: auto;
  scrollbar-width: thin;
  scrollbar-color: var(--scrollbar-thumb) transparent;
  white-space: pre-wrap;
  word-wrap: break-word;
  word-break: break-word;
  caret-color: var(--primary-color);
  tab-size: 2;
  -moz-tab-size: 2;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  text-rendering: geometricPrecision;
}

.editor-textarea::selection {
  background: rgba(59, 130, 246, 0.35);
}

.editor-textarea::-moz-selection {
  background: rgba(59, 130, 246, 0.35);
}

/* 滚动条在 textarea 上（原在 .editor-main） */
.editor-textarea::-webkit-scrollbar {
  width: 12px;
  height: 12px;
}

.editor-textarea::-webkit-scrollbar-track {
  background: transparent;
}

.editor-textarea::-webkit-scrollbar-thumb {
  background: var(--scrollbar-thumb);
  border-radius: 6px;
  border: 3px solid var(--editor-bg);
  transition: background var(--transition-fast);
}

.editor-textarea::-webkit-scrollbar-thumb:hover {
  background: var(--scrollbar-thumb-hover);
}

.editor-textarea::-webkit-scrollbar-corner {
  background: transparent;
}

.editor-textarea::placeholder {
  color: var(--text-placeholder);
  -webkit-text-fill-color: var(--text-placeholder);
  opacity: 1;
  font-style: italic;
}

.editor-textarea:focus {
  outline: none;
}

.editor-textarea.large-file {
  /* 需要产生 scroll 事件以驱动虚拟滚动；hidden 会导致高亮与正文错位 */
  overflow-y: auto;
  overflow-x: auto;
}

/* ========================================
   状态栏
   ======================================== */

.status-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 20px;
  background: var(--bg-secondary);
  border-top: 1px solid var(--border-color);
  font-size: 12px;
  color: var(--text-tertiary);
  flex-shrink: 0;
}

.status-left,
.status-right {
  display: flex;
  align-items: center;
  gap: 12px;
}

.status-bar .divider {
  width: 1px;
  height: 14px;
  background: var(--border-color);
  opacity: 0.6;
}

.status-bar span {
  transition: color var(--transition-fast);
}

.status-bar span:hover {
  color: var(--text-secondary);
}

/* ========================================
   搜索匹配高亮
   ======================================== */

:global(.search-match) {
  background: rgba(59, 130, 246, 0.2);
  border-radius: 3px;
  padding: 1px 2px;
  box-shadow: 0 0 0 1px rgba(59, 130, 246, 0.1);
}

:global(.search-match-current) {
  background: rgba(59, 130, 246, 0.45);
  border-radius: 3px;
  padding: 1px 2px;
  box-shadow: 0 0 0 2px rgba(59, 130, 246, 0.3);
  animation: pulse 1.5s ease-in-out infinite;
}

/* ========================================
   关键字高亮
   ======================================== */

:global(.keyword-highlight) {
  border-radius: 4px;
  padding: 2px 6px;
  font-weight: 700;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.1);
}

:global(.keyword-todo) {
  color: #f59e0b;
  background: rgba(245, 158, 11, 0.12);
  border: 1px solid rgba(245, 158, 11, 0.3);
}

:global(.keyword-fixme) {
  color: #ef4444;
  background: rgba(239, 68, 68, 0.12);
  border: 1px solid rgba(239, 68, 68, 0.3);
}

:global(.keyword-note) {
  color: #3b82f6;
  background: rgba(59, 130, 246, 0.12);
  border: 1px solid rgba(59, 130, 246, 0.3);
}

:global(.keyword-hack) {
  color: #a855f7;
  background: rgba(168, 85, 247, 0.12);
  border: 1px solid rgba(168, 85, 247, 0.3);
}

:global(.keyword-bug) {
  color: #ef4444;
  background: rgba(239, 68, 68, 0.12);
  border: 1px solid rgba(239, 68, 68, 0.3);
}

:global(.keyword-optimize) {
  color: #10b981;
  background: rgba(16, 185, 129, 0.12);
  border: 1px solid rgba(16, 185, 129, 0.3);
}

/* ========================================
   响应式设计
   ======================================== */

@media (max-width: 1024px) {
  .editor-toolbar {
    padding: 8px 16px;
  }
  
  .search-input {
    width: 180px;
  }
}

@media (max-width: 768px) {
  .line-numbers {
    width: 48px;
  }
  
  .line-number {
    padding: 0 8px;
    font-size: 12px;
  }
  
  .editor-textarea,
  .highlight-layer {
    padding: 16px 20px;
    left: 20px;
    right: 20px;
    font-size: 13px;
  }
}

/* ========================================
   打印样式
   ======================================== */

@media print {
  .editor-toolbar,
  .status-bar,
  .line-numbers {
    display: none;
  }
  
  .editor-textarea {
    padding: 0;
    color: #000;
  }
}

/* ========================================
   高对比度模式支持
   ======================================== */

@media (prefers-contrast: high) {
  .editor-textarea {
    caret-color: #000;
  }
  
  :global(.search-match-current) {
    outline: 2px solid currentColor;
    outline-offset: 2px;
  }
}

/* ========================================
   减少动画偏好
   ======================================== */

@media (prefers-reduced-motion: reduce) {
  *,
  *::before,
  *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
  }
}
</style>
