<script setup lang="ts">
import { computed, ref, watch, nextTick, onUnmounted } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { state, openNote, deleteNote, requestPrimaryNewNote } from '../store'
import { isNoteGroupItem, isNotebookItem } from '../utils/sidebarSelection'
import { tipTapHtmlToPlainText } from '../utils/richText'
import type { Note, Notebook, NoteGroup } from '../types'

const previews = ref<Record<string, string>>({})
const loadingPaths = ref<Set<string>>(new Set())
const cardSearch = ref('')

const CARD_CTX_MENU_W = 168
const cardContextMenu = ref({
  open: false,
  x: 0,
  y: 0,
  /** note：笔记卡片；blank：网格空白区 */
  kind: null as 'note' | 'blank' | null,
  note: null as Note | null
})

const deleteModal = ref({
  open: false,
  note: null as Note | null
})

let cardCtxCloser: ((ev: MouseEvent) => void) | null = null

type FolderSelectable = NoteGroup | Notebook
type FolderCardNote = Note & { notebookName: string }

const folder = computed<FolderSelectable | null>(() => {
  const sel = state.selectedItem
  if (isNotebookItem(sel, state.noteGroups)) return sel
  if (isNoteGroupItem(sel, state.noteGroups)) return sel
  return null
})

const folderNotes = computed<FolderCardNote[]>(() => {
  const f = folder.value
  if (!f) return []
  if (isNotebookItem(f, state.noteGroups)) {
    return (f.children || []).map((n) => ({ ...n, notebookName: f.name }))
  }
  const out: FolderCardNote[] = []
  for (const nb of f.children || []) {
    for (const n of nb.children || []) {
      out.push({ ...n, notebookName: nb.name })
    }
  }
  return out
})

const noteCount = computed(() => folderNotes.value.length)
const notebookCount = computed(() => {
  const f = folder.value
  if (!f) return 0
  return isNotebookItem(f, state.noteGroups) ? 1 : (f.children || []).length
})
const selectedIsGroup = computed(
  () => !!folder.value && isNoteGroupItem(folder.value, state.noteGroups)
)

const filteredNotes = computed<FolderCardNote[]>(() => {
  const notes = folderNotes.value
  if (!notes.length) return []
  const q = cardSearch.value.trim().toLowerCase()
  if (!q) return notes
  return notes.filter(
    (n) =>
      n.name.toLowerCase().includes(q) ||
      n.notebookName.toLowerCase().includes(q)
  )
})

function formatCardDate(ts: number): string {
  if (!ts) return ''
  const ms = ts > 1e12 ? ts : ts * 1000
  const d = new Date(ms)
  return d.toLocaleDateString('zh-CN', { year: 'numeric', month: 'numeric', day: 'numeric' })
}

function buildPreview(raw: string, path: string): string {
  const lower = path.toLowerCase()
  const plain = lower.endsWith('.html') || lower.endsWith('.htm') ? tipTapHtmlToPlainText(raw) : raw
  const oneLine = plain.replace(/\s+/g, ' ').trim()
  const max = 140
  if (oneLine.length <= max) return oneLine
  return oneLine.slice(0, max).trimEnd() + '…'
}

async function loadPreviewForNote(note: Note) {
  const p = note.path
  if (previews.value[p] !== undefined || loadingPaths.value.has(p)) return
  loadingPaths.value.add(p)
  try {
    const raw = await invoke<string>('read_file', { path: p })
    previews.value = { ...previews.value, [p]: buildPreview(raw, p) }
  } catch {
    previews.value = { ...previews.value, [p]: '' }
  } finally {
    loadingPaths.value.delete(p)
  }
}

function runPreviewLoads(notes: FolderCardNote[]) {
  if (!notes.length) {
    previews.value = {}
    return
  }
  const keep: Record<string, string> = {}
  for (const n of notes) {
    if (previews.value[n.path] !== undefined) keep[n.path] = previews.value[n.path]
  }
  previews.value = keep
  void Promise.all(notes.map((n) => loadPreviewForNote(n)))
}

watch(folderNotes, runPreviewLoads, { immediate: true, deep: true })

function onCardClick(note: Note) {
  void openNote(note)
}

function closeCardContextMenu() {
  cardContextMenu.value.open = false
  cardContextMenu.value.kind = null
  cardContextMenu.value.note = null
}

function placeCardContextMenu(e: MouseEvent) {
  const pad = 6
  return {
    x: Math.max(pad, Math.min(e.clientX, window.innerWidth - CARD_CTX_MENU_W - pad)),
    y: Math.max(pad, Math.min(e.clientY, window.innerHeight - 100 - pad))
  }
}

function openCardContextMenu(e: MouseEvent, note: Note) {
  e.preventDefault()
  e.stopPropagation()
  const { x, y } = placeCardContextMenu(e)
  cardContextMenu.value = { open: true, x, y, kind: 'note', note }
}

function openBlankContextMenu(e: MouseEvent) {
  const t = e.target as HTMLElement
  if (t.closest('.fig1-card')) return
  e.preventDefault()
  const { x, y } = placeCardContextMenu(e)
  cardContextMenu.value = { open: true, x, y, kind: 'blank', note: null }
}

function onPanelCtxNewNote() {
  closeCardContextMenu()
  requestPrimaryNewNote()
}

function onCardCtxOpen() {
  const n = cardContextMenu.value.note
  closeCardContextMenu()
  if (n) void openNote(n)
}

function onCardCtxDelete() {
  const n = cardContextMenu.value.note
  closeCardContextMenu()
  if (n) deleteModal.value = { open: true, note: n }
}

function closeDeleteModal() {
  deleteModal.value.open = false
  deleteModal.value.note = null
}

async function confirmDeleteNote() {
  const n = deleteModal.value.note
  if (!n) return
  try {
    await deleteNote(n.path)
    const next = { ...previews.value }
    delete next[n.path]
    previews.value = next
  } catch (error) {
    console.error('删除失败:', error)
    window.alert('删除失败: ' + (error instanceof Error ? error.message : String(error)))
  } finally {
    closeDeleteModal()
  }
}

function bindCardCtxCloser() {
  unbindCardCtxCloser()
  nextTick(() => {
    cardCtxCloser = (ev: MouseEvent) => {
      const menu = document.querySelector('.np-card-ctx-menu')
      if (menu && menu.contains(ev.target as Node)) return
      closeCardContextMenu()
      unbindCardCtxCloser()
    }
    window.addEventListener('mousedown', cardCtxCloser, true)
  })
}

function unbindCardCtxCloser() {
  if (cardCtxCloser) {
    window.removeEventListener('mousedown', cardCtxCloser, true)
    cardCtxCloser = null
  }
}

watch(
  () => cardContextMenu.value.open,
  (open) => {
    if (open) bindCardCtxCloser()
    else unbindCardCtxCloser()
  }
)

onUnmounted(() => {
  unbindCardCtxCloser()
})

function previewFor(note: Note) {
  const v = previews.value[note.path]
  if (v === undefined) return '加载预览中…'
  if (!v) return '（暂无正文预览）'
  return v
}
</script>

<template>
  <div v-if="folder" class="fig1-browse-panel">
    <div class="fig1-search-row">
      <svg class="fig1-search-icon" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <circle cx="11" cy="11" r="8" />
        <path d="m21 21-4.35-4.35" />
      </svg>
      <input
        v-model="cardSearch"
        type="search"
        class="fig1-search-input"
        placeholder="搜索笔记 (F6)"
        autocomplete="off"
      />
    </div>

    <header class="fig1-subheader">
      <div class="fig1-subheader-title-row">
        <h2 class="fig1-subheader-title">{{ folder.name }}</h2>
        <span class="fig1-chevron" aria-hidden="true">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <polyline points="6 9 12 15 18 9" />
          </svg>
        </span>
      </div>
      <div class="fig1-subheader-meta">
        <span class="fig1-meta-count">{{ noteCount }} 条笔记</span>
        <span v-if="selectedIsGroup" class="fig1-meta-count"> · 来自 {{ notebookCount }} 个文件夹</span>
      </div>
    </header>

    <div class="fig1-grid" @contextmenu.prevent="openBlankContextMenu">
      <button
        v-for="note in filteredNotes"
        :key="note.id"
        type="button"
        class="fig1-card"
        :class="{ 'fig1-card--current': state.editor.currentNote?.path === note.path }"
        @click="onCardClick(note)"
        @contextmenu.prevent="openCardContextMenu($event, note)"
      >
        <div class="fig1-card-title">{{ note.name }}</div>
        <div v-if="selectedIsGroup" class="fig1-card-folder">{{ note.notebookName }}</div>
        <p class="fig1-card-preview">{{ previewFor(note) }}</p>
        <div class="fig1-card-time">{{ formatCardDate(note.modifiedAt) }}</div>
      </button>
    </div>
  </div>

  <Teleport to="body">
    <ul
      v-if="cardContextMenu.open"
      class="np-ctx-menu np-card-ctx-menu"
      role="menu"
      :style="{ left: cardContextMenu.x + 'px', top: cardContextMenu.y + 'px', minWidth: CARD_CTX_MENU_W + 'px' }"
      @contextmenu.prevent
    >
      <template v-if="cardContextMenu.kind === 'note'">
        <li role="menuitem" class="np-ctx-item" @click="onCardCtxOpen">打开</li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item np-ctx-item--danger" @click="onCardCtxDelete">删除</li>
      </template>
      <template v-else-if="cardContextMenu.kind === 'blank'">
        <li role="menuitem" class="np-ctx-item" @click="onPanelCtxNewNote">新建笔记</li>
      </template>
    </ul>
  </Teleport>

  <Teleport to="body">
    <div
      v-if="deleteModal.open && deleteModal.note"
      class="np-modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-labelledby="card-delete-modal-title"
      @click.self="closeDeleteModal"
    >
      <div class="np-modal-dialog np-modal-dialog--sm">
        <h3 id="card-delete-modal-title" class="np-modal-title">确认删除</h3>
        <p class="np-modal-body">
          确定要删除笔记「{{ deleteModal.note.name }}」吗？此操作不可恢复。
        </p>
        <div class="np-modal-actions">
          <button type="button" class="np-modal-btn np-modal-btn--secondary" @click="closeDeleteModal">取消</button>
          <button type="button" class="np-modal-btn np-modal-btn--danger" @click="confirmDeleteNote">确认删除</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
/* 与参考图1一致：右侧整区固定为浅底 + 白卡片（与全局深色主题并存） */
.fig1-browse-panel {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: #eceef1;
  color: #1a1a1a;
  font-family: var(--app-font-family, 'Microsoft YaHei', 'PingFang SC', sans-serif);
}

.fig1-search-row {
  flex-shrink: 0;
  position: relative;
  padding: 12px 16px 10px;
  background: #f6f7f9;
  border-bottom: 1px solid #e2e5ea;
}

.fig1-search-icon {
  position: absolute;
  left: 28px;
  top: 50%;
  transform: translateY(-50%);
  color: #9ca3af;
  pointer-events: none;
}

.fig1-search-input {
  width: 100%;
  box-sizing: border-box;
  padding: 10px 12px 10px 40px;
  border: 1px solid #e5e7eb;
  border-radius: 10px;
  font-size: 14px;
  color: #111827;
  background: #fff;
  outline: none;
  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.04);
}

.fig1-search-input::placeholder {
  color: #9ca3af;
}

.fig1-search-input:focus {
  border-color: #22c55e;
  box-shadow: 0 0 0 3px rgba(34, 197, 94, 0.18);
}

.fig1-subheader {
  flex-shrink: 0;
  padding: 12px 18px 10px;
  background: #f0f2f5;
  border-bottom: 1px solid #e2e5ea;
}

.fig1-subheader-title-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.fig1-subheader-title {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  color: #111827;
  letter-spacing: -0.02em;
}

.fig1-chevron {
  display: flex;
  color: #9ca3af;
}

.fig1-subheader-meta {
  margin-top: 4px;
}

.fig1-meta-count {
  font-size: 13px;
  color: #6b7280;
  font-weight: 500;
}

.fig1-grid {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 18px 18px 28px;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(268px, 1fr));
  gap: 16px;
  align-content: start;
}

.fig1-card {
  margin: 0;
  padding: 16px 16px 12px;
  text-align: left;
  border: 1px solid #e8eaed;
  border-radius: 10px;
  background: #ffffff;
  box-shadow: 0 1px 3px rgba(15, 23, 42, 0.07);
  cursor: pointer;
  transition:
    box-shadow 0.18s ease,
    border-color 0.18s ease,
    transform 0.18s ease;
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-height: 124px;
}

.fig1-card:hover {
  border-color: #d1d5db;
  box-shadow: 0 6px 18px rgba(15, 23, 42, 0.1);
  transform: translateY(-2px);
}

.fig1-card--current {
  border-color: #22c55e;
  box-shadow: 0 0 0 1px #22c55e, 0 4px 14px rgba(34, 197, 94, 0.2);
}

.fig1-card-title {
  font-size: 15px;
  font-weight: 700;
  color: #111827;
  line-height: 1.35;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.fig1-card-preview {
  margin: 0;
  flex: 1;
  font-size: 13px;
  line-height: 1.55;
  color: #6b7280;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
  word-break: break-word;
}

.fig1-card-folder {
  font-size: 12px;
  color: #4b5563;
}

.fig1-card-time {
  font-size: 12px;
  color: #5b8fc7;
  margin-top: auto;
  padding-top: 4px;
}

/* 与侧栏删除弹窗一致（Teleport 内容会带上 scoped 标记） */
.np-modal-overlay {
  position: fixed;
  inset: 0;
  z-index: 100002;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: rgba(0, 0, 0, 0.45);
}

.np-modal-dialog {
  width: 100%;
  max-width: 420px;
  background: var(--bg-secondary, #161b22);
  border: 1px solid var(--border-color, #30363d);
  border-radius: 12px;
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.45);
  padding: 20px 22px;
}

.np-modal-dialog--sm {
  max-width: 400px;
}

.np-modal-title {
  margin: 0 0 12px;
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary, #e6edf3);
}

.np-modal-body {
  margin: 0 0 18px;
  font-size: 14px;
  line-height: 1.6;
  color: var(--text-secondary, #8b949e);
}

.np-modal-actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}

.np-modal-btn {
  padding: 8px 16px;
  border-radius: 8px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  border: 1px solid transparent;
}

.np-modal-btn--secondary {
  background: var(--bg-tertiary, #21262d);
  border-color: var(--border-color, #30363d);
  color: var(--text-primary, #e6edf3);
}

.np-modal-btn--secondary:hover {
  background: var(--hover-bg, rgba(255, 255, 255, 0.06));
}

.np-modal-btn--danger {
  background: #dc2626;
  color: #fff;
}

.np-modal-btn--danger:hover {
  background: #b91c1c;
}
</style>
