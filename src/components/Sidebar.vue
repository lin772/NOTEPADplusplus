<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { basename, join } from '@tauri-apps/api/path'
import { open, save } from '@tauri-apps/plugin-dialog'
import type { NoteGroup, Notebook, Note } from '../types'
import {
  state,
  loadNotebooks,
  createNotebookGroup,
  createNotebookInGroup,
  createNote,
  deleteNotebookGroup,
  deleteNotebook,
  deleteNote,
  renameNotebookGroup,
  renameNotebook,
  renameNote,
  openNote,
  toggleGroupExpanded,
  setTheme,
  hasDuplicateNoteName,
  normalizeNoteStemForCreate,
  selectItem as setSelectedItem,
  moveNotebookToGroup,
  moveNoteToNotebook,
  reorderNotebook,
  reorderNote,
  reorderNotebookGroup,
  persistSidebarExpandedState,
  reapplyPersistedSidebarExpand,
  registerPrimaryNewNoteHandler
} from '../store'

const searchQuery = ref('')
const selectedId = computed(() => state.selectedItem?.id || '')

/** 当前树操作所在外层文件夹路径（用于焦点等） */
const lastFocusedGroupPath = ref<string | null>(null)

function pathEq(a: string, b: string): boolean {
  return a.replace(/\\/g, '/').trim() === b.replace(/\\/g, '/').trim()
}

/** 从完整 state 解析笔记本（搜索过滤下的 notebook 可能带截断的 children） */
function findNotebookInStateByPath(nbPath: string): { group: NoteGroup; notebook: Notebook } | null {
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      if (pathEq(nb.path, nbPath)) return { group: g, notebook: nb }
    }
  }
  return null
}

/** 从完整 state 解析笔记在所属笔记本中的下标 */
function findNoteSiblingIndex(notePath: string): { notebook: Notebook; index: number } | null {
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      const i = nb.children.findIndex((n) => pathEq(n.path, notePath))
      if (i >= 0) return { notebook: nb, index: i }
    }
  }
  return null
}

function groupOrderIndex(group: NoteGroup): number {
  return state.noteGroups.findIndex((x) => pathEq(x.path, group.path))
}

function canMoveGroupUp(g: NoteGroup | null): boolean {
  if (!g) return false
  return groupOrderIndex(g) > 0
}

function canMoveGroupDown(g: NoteGroup | null): boolean {
  if (!g) return false
  const i = groupOrderIndex(g)
  return i >= 0 && i < state.noteGroups.length - 1
}

function canMoveNotebookUp(nb: Notebook | null): boolean {
  if (!nb) return false
  const hit = findNotebookInStateByPath(nb.path)
  if (!hit) return false
  const i = (hit.group.children || []).findIndex((x) => pathEq(x.path, nb.path))
  return i > 0
}

function canMoveNotebookDown(nb: Notebook | null): boolean {
  if (!nb) return false
  const hit = findNotebookInStateByPath(nb.path)
  if (!hit) return false
  const kids = hit.group.children || []
  const i = kids.findIndex((x) => pathEq(x.path, nb.path))
  return i >= 0 && i < kids.length - 1
}

function canMoveNoteUp(n: Note | null): boolean {
  if (!n) return false
  const hit = findNoteSiblingIndex(n.path)
  return hit !== null && hit.index > 0
}

function canMoveNoteDown(n: Note | null): boolean {
  if (!n) return false
  const hit = findNoteSiblingIndex(n.path)
  if (!hit) return false
  return hit.index < hit.notebook.children.length - 1
}

type DragPayload =
  | { kind: 'group'; path: string }
  | { kind: 'notebook'; path: string; groupPath: string }
  | { kind: 'note'; path: string }

/** 插入占位线语义（与 Rust 排序文件无关，仅 UI） */
const DROP_HEAD = '__drop_head__'
const DROP_END = '__drop_end__'

type TreeDropSlot =
  | null
  | { zone: 'l1'; anchorId: string; before: boolean }
  | { zone: 'l2'; groupId: string; anchorPath: string; before: boolean }
  | { zone: 'l3'; notebookPath: string; anchorPath: string; before: boolean }

const dragPayload = ref<DragPayload | null>(null)
const treeDropSlot = ref<TreeDropSlot>(null)

function dndEnabled(): boolean {
  return !searchQuery.value.trim()
}

function dropInsertBefore(e: DragEvent, el: HTMLElement): boolean {
  const r = el.getBoundingClientRect()
  return e.clientY < r.top + r.height / 2
}

function isNoteItem(sel: unknown): sel is Note {
  return typeof sel === 'object' && sel !== null && 'modifiedAt' in sel && !('children' in sel)
}

function isNotebookItem(sel: unknown): sel is Notebook {
  if (typeof sel !== 'object' || sel === null || !('children' in sel)) return false
  if ('modifiedAt' in sel) return false
  if (state.noteGroups.some((g) => pathEq(g.path, (sel as NoteGroup).path))) return false
  return state.noteGroups.some((g) => (g.children || []).some((nb) => pathEq(nb.path, (sel as Notebook).path)))
}

function isNoteGroupItem(sel: unknown): sel is NoteGroup {
  if (typeof sel !== 'object' || sel === null || !('children' in sel)) return false
  return state.noteGroups.some((g) => pathEq(g.path, (sel as NoteGroup).path))
}

function resolveGroupPathForTreeItem(sel: typeof state.selectedItem): string | null {
  if (!sel) return null
  if (isNoteItem(sel)) {
    const note = sel as Note
    const np = note.path.replace(/\\/g, '/')
    for (const g of state.noteGroups) {
      for (const nb of g.children || []) {
        if (nb.children.some((n) => n.path.replace(/\\/g, '/') === np)) return g.path
      }
    }
    return null
  }
  if (isNotebookItem(sel)) {
    const nb = sel as Notebook
    const p = nb.path.replace(/\\/g, '/')
    for (const g of state.noteGroups) {
      if ((g.children || []).some((x) => x.path.replace(/\\/g, '/') === p)) return g.path
    }
    return null
  }
  if (!('children' in sel)) return null
  const p = (sel as NoteGroup).path.replace(/\\/g, '/')
  for (const g of state.noteGroups) {
    if (g.path.replace(/\\/g, '/') === p) return g.path
  }
  return null
}

watch(
  () => state.selectedItem,
  (sel) => {
    const gp = resolveGroupPathForTreeItem(sel)
    if (gp) lastFocusedGroupPath.value = gp
  }
)

/** 笔记本与下属笔记之间的树形缩进（竖线整体左右移动），全局一致并持久化 */
const TREE_INDENT_STORAGE_KEY = 'notepad-plus-plus-tree-indent'
const TREE_INDENT_MIN = 10
/** 与侧栏最小宽度匹配，避免树缩进最大时挤没标题与控制钮 */
const TREE_INDENT_MAX = 84
const treeIndentPx = ref(26)

function readTreeIndentFromStorage(): number {
  if (typeof localStorage === 'undefined') return 26
  try {
    const n = parseInt(localStorage.getItem(TREE_INDENT_STORAGE_KEY) || '', 10)
    if (Number.isFinite(n)) return Math.min(TREE_INDENT_MAX, Math.max(TREE_INDENT_MIN, n))
  } catch {
    /* ignore */
  }
  return 26
}

function persistTreeIndent() {
  if (typeof localStorage === 'undefined') return
  try {
    localStorage.setItem(TREE_INDENT_STORAGE_KEY, String(treeIndentPx.value))
  } catch {
    /* ignore */
  }
}

let treeIndentDragging = false
let treeIndentStartX = 0
let treeIndentStartVal = 0

function onTreeIndentMouseMove(e: MouseEvent) {
  if (!treeIndentDragging) return
  const dx = e.clientX - treeIndentStartX
  treeIndentPx.value = Math.min(
    TREE_INDENT_MAX,
    Math.max(TREE_INDENT_MIN, treeIndentStartVal + dx)
  )
}

function onTreeIndentMouseUp() {
  if (!treeIndentDragging) return
  treeIndentDragging = false
  document.body.style.cursor = ''
  document.body.style.userSelect = ''
  document.removeEventListener('mousemove', onTreeIndentMouseMove, true)
  document.removeEventListener('mouseup', onTreeIndentMouseUp, true)
  persistTreeIndent()
}

function onTreeIndentMouseDown(e: MouseEvent) {
  e.preventDefault()
  e.stopPropagation()
  treeIndentDragging = true
  treeIndentStartX = e.clientX
  treeIndentStartVal = treeIndentPx.value
  document.body.style.cursor = 'col-resize'
  document.body.style.userSelect = 'none'
  document.addEventListener('mousemove', onTreeIndentMouseMove, true)
  document.addEventListener('mouseup', onTreeIndentMouseUp, true)
}

const filteredNoteGroups = computed(() => {
  const q = searchQuery.value.trim().toLowerCase()
  if (!q) return state.noteGroups
  const out: NoteGroup[] = []
  for (const g of state.noteGroups) {
    const gmatch = g.name.toLowerCase().includes(q)
    const notebooks: Notebook[] = []
    for (const nb of g.children || []) {
      const nbmatch = nb.name.toLowerCase().includes(q)
      if (nbmatch) {
        notebooks.push(nb)
      }
    }
    if (gmatch) {
      out.push({ ...g, children: g.children || [] })
    } else if (notebooks.length) {
      out.push({ ...g, children: notebooks })
    }
  }
  return out
})

function handleGroupRowClick(group: NoteGroup) {
  lastFocusedGroupPath.value = group.path
  setSelectedItem(group)
}

async function handleNotebookRowClick(notebook: Notebook) {
  const gp = resolveGroupPathForTreeItem(notebook)
  if (gp) lastFocusedGroupPath.value = gp
  setSelectedItem(notebook)
}

async function handleNoteClick(note: Note) {
  const np = note.path.replace(/\\/g, '/')
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      if (nb.children.some((n) => n.path.replace(/\\/g, '/') === np)) {
        let changed = false
        if (!g.isExpanded) {
          g.isExpanded = true
          changed = true
        }
        if (!nb.isExpanded) {
          nb.isExpanded = true
          changed = true
        }
        if (changed) persistSidebarExpandedState()
        break
      }
    }
  }
  await openNote(note)
}

function onNotebookNameClick(notebook: Notebook) {
  setSelectedItem(notebook)
  if (notebook.isExpanded === false) {
    notebook.isExpanded = true
    persistSidebarExpandedState()
  }
}

type CreateItemKind = 'notebook_group' | 'inner_folder' | 'note'

/** 新建文件夹 / 子文件夹 / 笔记：先弹窗输入名称，确认后再创建 */
const createItemModal = ref({
  open: false,
  kind: 'notebook_group' as CreateItemKind,
  group: null as NoteGroup | null,
  notebook: null as Notebook | null
})
const createInputValue = ref('')

function openCreateItemModal(
  kind: CreateItemKind,
  payload: { group?: NoteGroup | null; notebook?: Notebook | null }
) {
  createInputValue.value = ''
  createItemModal.value = {
    open: true,
    kind,
    group: payload.group ?? null,
    notebook: payload.notebook ?? null
  }
  nextTick(() => {
    document.getElementById('create-item-input')?.focus()
  })
}

function closeCreateItemModal() {
  createItemModal.value.open = false
}

function openCreateNotebookGroupModal() {
  openCreateItemModal('notebook_group', {})
}

/** 图1 主按钮「新建笔记」：优先在当前选中笔记本下新建，否则用树中第一个笔记本，再无则新建外层文件夹 */
function resolveDefaultNotebookForNewNote(): Notebook | null {
  const sel = state.selectedItem
  if (isNotebookItem(sel)) return sel
  if (isNoteGroupItem(sel)) {
    const first = (sel.children || [])[0]
    if (first) return first
  }
  if (isNoteItem(sel)) {
    const hit = findNoteSiblingIndex(sel.path)
    return hit?.notebook ?? null
  }
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      return nb
    }
  }
  return null
}

function onFig1PrimaryCreate() {
  const nb = resolveDefaultNotebookForNewNote()
  if (nb) {
    openCreateItemModal('note', { notebook: nb })
    return
  }
  openCreateNotebookGroupModal()
}

/** 图1 次按钮：在选中外层文件夹下新建子文件夹；选中笔记本则在其所属组下新建；否则新建最外层 */
function onFig1SecondaryCreate() {
  const sel = state.selectedItem
  if (isNoteGroupItem(sel)) {
    openCreateItemModal('inner_folder', { group: sel })
    return
  }
  if (isNotebookItem(sel)) {
    const hit = findNotebookInStateByPath(sel.path)
    if (hit) {
      openCreateItemModal('inner_folder', { group: hit.group })
      return
    }
  }
  if (isNoteItem(sel)) {
    const hit = findNoteSiblingIndex(sel.path)
    if (hit) {
      const wrap = findNotebookInStateByPath(hit.notebook.path)
      if (wrap) {
        openCreateItemModal('inner_folder', { group: wrap.group })
        return
      }
    }
  }
  openCreateNotebookGroupModal()
}

function formatCreateError(error: unknown): string {
  if (typeof error === 'string') return error
  const msg =
    error && typeof error === 'object' && 'message' in error && typeof (error as { message: unknown }).message === 'string'
      ? (error as { message: string }).message
      : String(error)
  return msg || '未知错误'
}

async function confirmCreateItem() {
  const m = createItemModal.value
  const raw = createInputValue.value.trim()
  if (!raw) {
    m.open = false
    return
  }
  try {
    if (m.kind === 'notebook_group') {
      if (state.noteGroups.some((g) => g.name.toLowerCase() === raw.toLowerCase())) {
        window.alert('已存在同名的外层文件夹，请换一个名称。')
        return
      }
      const g = await createNotebookGroup(raw)
      lastFocusedGroupPath.value = g.path
    } else if (m.kind === 'inner_folder' && m.group) {
      const nbs = m.group.children || []
      if (nbs.some((nb) => nb.name.toLowerCase() === raw.toLowerCase())) {
        window.alert('该外层文件夹下已有同名笔记本文件夹，请换一个名称。')
        return
      }
      lastFocusedGroupPath.value = m.group.path
      await createNotebookInGroup(m.group.path, raw)
    } else if (m.kind === 'note' && m.notebook) {
      const stem = normalizeNoteStemForCreate(raw)
      if (!stem) {
        window.alert('笔记名称无效，请输入有效名称。')
        return
      }
      if (hasDuplicateNoteName(m.notebook, stem)) {
        window.alert('该笔记本下已有同名笔记，请换一个名称。')
        return
      }
      const nb = m.notebook
      if (!nb.isExpanded) nb.isExpanded = true
      const note = await createNote(nb.path, stem)
      await openNote(note)
      persistSidebarExpandedState()
    }
    m.open = false
  } catch (error) {
    console.error('创建失败:', error)
    window.alert('创建失败：' + formatCreateError(error))
  }
}

type DeleteKind = 'group' | 'notebook' | 'note'

/** 删除确认弹窗 */
const deleteModal = ref({
  open: false,
  kind: 'notebook' as DeleteKind,
  group: null as NoteGroup | null,
  notebook: null as Notebook | null,
  note: null as Note | null
})

function openDeleteGroupModal(group: NoteGroup, event?: Event) {
  event?.stopPropagation()
  deleteModal.value = { open: true, kind: 'group', group, notebook: null, note: null }
}

function openDeleteNotebookModal(notebook: Notebook, event?: Event) {
  event?.stopPropagation()
  deleteModal.value = { open: true, kind: 'notebook', group: null, notebook, note: null }
}

function openDeleteNoteModal(note: Note, event?: Event) {
  event?.stopPropagation()
  deleteModal.value = { open: true, kind: 'note', group: null, notebook: null, note }
}

/** 右键菜单 */
const CTX_MENU_W = 200
const CTX_MENU_H = 380

const contextMenu = ref({
  open: false,
  x: 0,
  y: 0,
  kind: null as 'group' | 'notebook' | 'note' | null,
  group: null as NoteGroup | null,
  notebook: null as Notebook | null,
  note: null as Note | null
})

function closeContextMenu() {
  contextMenu.value.open = false
  contextMenu.value.kind = null
  contextMenu.value.group = null
  contextMenu.value.notebook = null
  contextMenu.value.note = null
}

function placeContextMenu(e: MouseEvent) {
  let x = e.clientX
  let y = e.clientY
  x = Math.max(6, Math.min(x, window.innerWidth - CTX_MENU_W - 6))
  y = Math.max(6, Math.min(y, window.innerHeight - CTX_MENU_H - 6))
  contextMenu.value.x = x
  contextMenu.value.y = y
}

function openGroupContextMenu(e: MouseEvent, group: NoteGroup) {
  e.preventDefault()
  placeContextMenu(e)
  contextMenu.value = {
    open: true,
    x: contextMenu.value.x,
    y: contextMenu.value.y,
    kind: 'group',
    group,
    notebook: null,
    note: null
  }
}

function openNotebookContextMenu(e: MouseEvent, notebook: Notebook) {
  e.preventDefault()
  placeContextMenu(e)
  contextMenu.value = {
    open: true,
    x: contextMenu.value.x,
    y: contextMenu.value.y,
    kind: 'notebook',
    group: null,
    notebook,
    note: null
  }
}

function openNoteContextMenu(e: MouseEvent, notebook: Notebook, note: Note) {
  e.preventDefault()
  placeContextMenu(e)
  contextMenu.value = {
    open: true,
    x: contextMenu.value.x,
    y: contextMenu.value.y,
    kind: 'note',
    group: null,
    notebook,
    note
  }
}

function onCtxNewInnerFolder() {
  const g = contextMenu.value.group
  closeContextMenu()
  if (g) openCreateItemModal('inner_folder', { group: g })
}

function onCtxNewNote() {
  const nb = contextMenu.value.notebook
  closeContextMenu()
  if (nb) openCreateItemModal('note', { notebook: nb })
}

function onCtxDeleteGroup() {
  const g = contextMenu.value.group
  closeContextMenu()
  if (g) openDeleteGroupModal(g)
}

function onCtxDeleteNotebook() {
  const nb = contextMenu.value.notebook
  closeContextMenu()
  if (nb) openDeleteNotebookModal(nb)
}

function onCtxDeleteNote() {
  const n = contextMenu.value.note
  closeContextMenu()
  if (n) openDeleteNoteModal(n)
}

function onCtxRenameGroup() {
  const g = contextMenu.value.group
  closeContextMenu()
  if (g) openRenameGroupModal(g)
}

function onCtxRenameNotebook() {
  const nb = contextMenu.value.notebook
  closeContextMenu()
  if (nb) openRenameNotebookModal(nb)
}

function onCtxRenameNote() {
  const nb = contextMenu.value.notebook
  const n = contextMenu.value.note
  closeContextMenu()
  if (nb && n) openRenameNoteModal(nb, n)
}

async function onCtxRevealGroup() {
  const g = contextMenu.value.group
  closeContextMenu()
  if (!g) return
  try {
    await invoke('reveal_path_in_system', { path: g.path })
  } catch (err) {
    console.error(err)
    window.alert('无法在资源管理器中打开: ' + err)
  }
}

async function onCtxExportGroup() {
  const g = contextMenu.value.group
  closeContextMenu()
  if (!g) return
  try {
    const parent = await open({ directory: true, title: '选择要导出到的文件夹' })
    if (parent === null || Array.isArray(parent)) return
    const leaf = await basename(g.path)
    const dest = await join(parent, leaf)
    await invoke('export_file_or_directory', { fromPath: g.path, toPath: dest })
    window.alert('导出完成。\n' + dest)
  } catch (err) {
    console.error(err)
    window.alert('导出失败: ' + err)
  }
}

async function onCtxRevealNotebook() {
  const nb = contextMenu.value.notebook
  closeContextMenu()
  if (!nb) return
  try {
    await invoke('reveal_path_in_system', { path: nb.path })
  } catch (err) {
    console.error(err)
    window.alert('无法在资源管理器中打开: ' + err)
  }
}

async function onCtxExportNotebook() {
  const nb = contextMenu.value.notebook
  closeContextMenu()
  if (!nb) return
  try {
    const parent = await open({ directory: true, title: '选择要导出到的文件夹' })
    if (parent === null || Array.isArray(parent)) return
    const leaf = await basename(nb.path)
    const dest = await join(parent, leaf)
    await invoke('export_file_or_directory', { fromPath: nb.path, toPath: dest })
    window.alert('导出完成。\n' + dest)
  } catch (err) {
    console.error(err)
    window.alert('导出失败: ' + err)
  }
}

async function onCtxRevealNote() {
  const n = contextMenu.value.note
  closeContextMenu()
  if (!n) return
  try {
    await invoke('reveal_path_in_system', { path: n.path })
  } catch (err) {
    console.error(err)
    window.alert('无法在资源管理器中打开: ' + err)
  }
}

async function onCtxExportNote() {
  const n = contextMenu.value.note
  closeContextMenu()
  if (!n) return
  try {
    const base = await basename(n.path)
    const dest = await save({
      title: '导出笔记',
      defaultPath: base
    })
    if (!dest) return
    await invoke('export_file_or_directory', { fromPath: n.path, toPath: dest })
    window.alert('导出完成。\n' + dest)
  } catch (err) {
    console.error(err)
    window.alert('导出失败: ' + err)
  }
}

async function moveGroupUp(group: NoteGroup) {
  if (!canMoveGroupUp(group)) return
  const i = groupOrderIndex(group)
  if (i <= 0) return
  try {
    await reorderNotebookGroup(group.path, state.noteGroups[i - 1].path, true)
  } catch (err) {
    console.error(err)
  }
}

async function moveGroupDown(group: NoteGroup) {
  if (!canMoveGroupDown(group)) return
  const i = groupOrderIndex(group)
  if (i < 0 || i >= state.noteGroups.length - 1) return
  try {
    await reorderNotebookGroup(group.path, state.noteGroups[i + 1].path, false)
  } catch (err) {
    console.error(err)
  }
}

async function moveNotebookUp(nb: Notebook) {
  if (!canMoveNotebookUp(nb)) return
  const hit = findNotebookInStateByPath(nb.path)
  if (!hit) return
  const kids = hit.group.children || []
  const i = kids.findIndex((x) => pathEq(x.path, nb.path))
  if (i <= 0) return
  try {
    await reorderNotebook(hit.notebook.path, kids[i - 1].path, true)
  } catch (err) {
    console.error(err)
  }
}

async function moveNotebookDown(nb: Notebook) {
  if (!canMoveNotebookDown(nb)) return
  const hit = findNotebookInStateByPath(nb.path)
  if (!hit) return
  const kids = hit.group.children || []
  const i = kids.findIndex((x) => pathEq(x.path, nb.path))
  if (i < 0 || i >= kids.length - 1) return
  try {
    await reorderNotebook(hit.notebook.path, kids[i + 1].path, false)
  } catch (err) {
    console.error(err)
  }
}

async function moveNoteUp(note: Note) {
  if (!canMoveNoteUp(note)) return
  const hit = findNoteSiblingIndex(note.path)
  if (!hit || hit.index <= 0) return
  const prev = hit.notebook.children[hit.index - 1]
  try {
    await reorderNote(note.path, prev.path, true)
  } catch (err) {
    console.error(err)
  }
}

async function moveNoteDown(note: Note) {
  if (!canMoveNoteDown(note)) return
  const hit = findNoteSiblingIndex(note.path)
  if (!hit || hit.index >= hit.notebook.children.length - 1) return
  const next = hit.notebook.children[hit.index + 1]
  try {
    await reorderNote(note.path, next.path, false)
  } catch (err) {
    console.error(err)
  }
}

async function onCtxMoveGroupUp() {
  const g = contextMenu.value.group
  if (!g || !canMoveGroupUp(g)) return
  closeContextMenu()
  await moveGroupUp(g)
}

async function onCtxMoveGroupDown() {
  const g = contextMenu.value.group
  if (!g || !canMoveGroupDown(g)) return
  closeContextMenu()
  await moveGroupDown(g)
}

async function onCtxMoveNotebookUp() {
  const raw = contextMenu.value.notebook
  if (!raw || !canMoveNotebookUp(raw)) return
  closeContextMenu()
  await moveNotebookUp(raw)
}

async function onCtxMoveNotebookDown() {
  const raw = contextMenu.value.notebook
  if (!raw || !canMoveNotebookDown(raw)) return
  closeContextMenu()
  await moveNotebookDown(raw)
}

async function onCtxMoveNoteUp() {
  const n = contextMenu.value.note
  if (!n || !canMoveNoteUp(n)) return
  closeContextMenu()
  await moveNoteUp(n)
}

async function onCtxMoveNoteDown() {
  const n = contextMenu.value.note
  if (!n || !canMoveNoteDown(n)) return
  closeContextMenu()
  await moveNoteDown(n)
}

function onReorderArrowGroupUp(group: NoteGroup, e: MouseEvent) {
  e.stopPropagation()
  void moveGroupUp(group)
}

function onReorderArrowGroupDown(group: NoteGroup, e: MouseEvent) {
  e.stopPropagation()
  void moveGroupDown(group)
}

function onReorderArrowNotebookUp(nb: Notebook, e: MouseEvent) {
  e.stopPropagation()
  void moveNotebookUp(nb)
}

function onReorderArrowNotebookDown(nb: Notebook, e: MouseEvent) {
  e.stopPropagation()
  void moveNotebookDown(nb)
}

function onReorderArrowNoteUp(note: Note, e: MouseEvent) {
  e.stopPropagation()
  void moveNoteUp(note)
}

function onReorderArrowNoteDown(note: Note, e: MouseEvent) {
  e.stopPropagation()
  void moveNoteDown(note)
}

let ctxCloser: ((ev: MouseEvent) => void) | null = null

function bindContextMenuCloser() {
  unbindContextMenuCloser()
  nextTick(() => {
    ctxCloser = (ev: MouseEvent) => {
      const t = ev.target as Node
      const menu = document.querySelector('.np-ctx-menu')
      if (menu && menu.contains(t)) return
      closeContextMenu()
      unbindContextMenuCloser()
    }
    window.addEventListener('mousedown', ctxCloser, true)
  })
}

function unbindContextMenuCloser() {
  if (ctxCloser) {
    window.removeEventListener('mousedown', ctxCloser, true)
    ctxCloser = null
  }
}

watch(
  () => contextMenu.value.open,
  (open) => {
    if (open) bindContextMenuCloser()
    else unbindContextMenuCloser()
  }
)

function closeDeleteModal() {
  deleteModal.value.open = false
}

async function confirmDelete() {
  const m = deleteModal.value
  try {
    if (m.kind === 'group' && m.group) {
      await deleteNotebookGroup(m.group.path)
    } else if (m.kind === 'notebook' && m.notebook) {
      await deleteNotebook(m.notebook.path)
    } else if (m.kind === 'note' && m.note) {
      await deleteNote(m.note.path)
    }
  } catch (error) {
    console.error('删除失败:', error)
  } finally {
    m.open = false
  }
}

type RenameKind = 'group' | 'notebook' | 'note'

/** 重命名弹窗 */
const renameModal = ref({
  open: false,
  kind: 'notebook' as RenameKind,
  group: null as NoteGroup | null,
  notebook: null as Notebook | null,
  note: null as Note | null,
  noteParent: null as Notebook | null
})
const renameInputValue = ref('')

function openRenameGroupModal(group: NoteGroup, event?: Event) {
  event?.stopPropagation()
  renameInputValue.value = group.name
  renameModal.value = {
    open: true,
    kind: 'group',
    group,
    notebook: null,
    note: null,
    noteParent: null
  }
}

function openRenameNotebookModal(notebook: Notebook, event?: Event) {
  event?.stopPropagation()
  renameInputValue.value = notebook.name
  renameModal.value = {
    open: true,
    kind: 'notebook',
    group: null,
    notebook,
    note: null,
    noteParent: null
  }
}

function openRenameNoteModal(notebook: Notebook, note: Note, event?: Event) {
  event?.stopPropagation()
  renameInputValue.value = note.name
  renameModal.value = {
    open: true,
    kind: 'note',
    group: null,
    notebook: null,
    note,
    noteParent: notebook
  }
}

function closeRenameModal() {
  renameModal.value.open = false
}

async function confirmRename() {
  const m = renameModal.value
  const raw = renameInputValue.value.trim()
  if (!raw) {
    m.open = false
    return
  }
  try {
    if (m.kind === 'group' && m.group) {
      if (raw === m.group.name) {
        m.open = false
        return
      }
      await renameNotebookGroup(m.group.path, raw)
    } else if (m.kind === 'notebook' && m.notebook) {
      if (raw === m.notebook.name) {
        m.open = false
        return
      }
      await renameNotebook(m.notebook.path, raw)
    } else if (m.kind === 'note' && m.note && m.noteParent) {
      const stem = normalizeNoteStemForCreate(raw)
      if (!stem) {
        m.open = false
        return
      }
      if (stem === m.note.name) {
        m.open = false
        return
      }
      const nameConflict = m.noteParent.children.some(
        (n) => n.path !== m.note!.path && n.name.toLowerCase() === stem.toLowerCase()
      )
      if (nameConflict) {
        m.open = false
        return
      }
      await renameNote(m.note.path, stem)
    }
    m.open = false
  } catch (error) {
    console.error('重命名失败:', error)
  }
}

function formatDate(timestamp: number): string {
  if (!timestamp) return ''
  const sec = timestamp > 1e12 ? Math.floor(timestamp / 1000) : timestamp
  const date = new Date(sec * 1000)
  const now = new Date()
  const diffDays = Math.floor((now.getTime() - date.getTime()) / (1000 * 60 * 60 * 24))

  if (diffDays < 0 || diffDays > 36500) {
    return date.toLocaleString('zh-CN', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
  }

  if (diffDays === 0) {
    return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
  } else if (diffDays === 1) {
    return '昨天'
  } else if (diffDays < 7) {
    return `${diffDays}天前`
  } else {
    return date.toLocaleDateString('zh-CN', { month: 'short', day: 'numeric' })
  }
}

function clearDragState() {
  dragPayload.value = null
  treeDropSlot.value = null
}

function onGroupDragStart(group: NoteGroup, e: DragEvent) {
  if (!dndEnabled()) {
    e.preventDefault()
    return
  }
  dragPayload.value = { kind: 'group', path: group.path }
  e.dataTransfer?.setData('text/plain', group.path)
  e.dataTransfer!.effectAllowed = 'move'
}

function onNotebookDragStart(notebook: Notebook, group: NoteGroup, e: DragEvent) {
  if (!dndEnabled()) {
    e.preventDefault()
    return
  }
  dragPayload.value = { kind: 'notebook', path: notebook.path, groupPath: group.path }
  e.dataTransfer?.setData('text/plain', notebook.path)
  e.dataTransfer!.effectAllowed = 'move'
}

function onNoteDragStart(note: Note, e: DragEvent) {
  if (!dndEnabled()) {
    e.preventDefault()
    return
  }
  dragPayload.value = { kind: 'note', path: note.path }
  e.dataTransfer?.setData('text/plain', note.path)
  e.dataTransfer!.effectAllowed = 'move'
}

function slotClearIfLeave(cur: Node, rel: Node | null) {
  if (rel && cur.contains(rel)) return
  treeDropSlot.value = null
}

/** 从一级标题行移入同块内的子列表时，不算离开有效拖放区 */
function slotClearIfLeaveGroupRow(row: Node, rel: Node | null) {
  if (rel && row.contains(rel)) return
  const branch = (row as HTMLElement).closest('.tree-branch-group')
  if (rel && branch && branch.contains(rel)) return
  treeDropSlot.value = null
}

/** 规则 3：三级文件不可落在一级文件夹行上 */
function onGroupDragOver(group: NoteGroup, e: DragEvent) {
  if (!dndEnabled()) return
  const d = dragPayload.value
  if (!d) {
    e.dataTransfer!.dropEffect = 'none'
    treeDropSlot.value = null
    return
  }
  if (d.kind === 'note') {
    e.dataTransfer!.dropEffect = 'none'
    treeDropSlot.value = null
    return
  }
  const row = e.currentTarget as HTMLElement
  if (d.kind === 'group') {
    if (pathEq(d.path, group.path)) {
      e.dataTransfer!.dropEffect = 'none'
      treeDropSlot.value = null
      return
    }
    e.preventDefault()
    e.dataTransfer!.dropEffect = 'move'
    treeDropSlot.value = { zone: 'l1', anchorId: group.id, before: dropInsertBefore(e, row) }
    return
  }
  if (d.kind === 'notebook') {
    e.preventDefault()
    e.dataTransfer!.dropEffect = 'move'
    if (!group.isExpanded) {
      group.isExpanded = true
      persistSidebarExpandedState()
    }
    const before = dropInsertBefore(e, row)
    treeDropSlot.value = before
      ? { zone: 'l2', groupId: group.id, anchorPath: DROP_HEAD, before: true }
      : { zone: 'l2', groupId: group.id, anchorPath: DROP_END, before: false }
  }
}

function onGroupDragLeave(_group: NoteGroup, e: DragEvent) {
  const rel = e.relatedTarget as Node | null
  const cur = e.currentTarget as Node
  slotClearIfLeaveGroupRow(cur, rel)
}

async function onGroupDrop(group: NoteGroup, e: DragEvent) {
  e.preventDefault()
  const d = dragPayload.value
  const slot = treeDropSlot.value
  const row = e.currentTarget as HTMLElement
  const before = dropInsertBefore(e, row)
  clearDragState()
  if (!d) return
  try {
    if (d.kind === 'group') {
      if (pathEq(d.path, group.path)) return
      await reorderNotebookGroup(d.path, group.path, before)
      return
    }
    if (d.kind === 'notebook') {
      const nbs = group.children || []
      if (pathEq(d.groupPath, group.path)) {
        if (nbs.length === 0) return
        if (slot?.zone === 'l2' && pathEq(slot.anchorPath, DROP_HEAD)) {
          await reorderNotebook(d.path, nbs[0].path, true)
        } else {
          const last = nbs[nbs.length - 1]
          if (pathEq(d.path, last.path)) return
          await reorderNotebook(d.path, last.path, false)
        }
        return
      }
      const newPath = await moveNotebookToGroup(d.path, group.path)
      const fresh = state.noteGroups.find((g) => pathEq(g.path, group.path))
      const kids = fresh?.children || []
      if (kids.length <= 1) return
      if (slot?.zone === 'l2' && pathEq(slot.anchorPath, DROP_HEAD)) {
        await reorderNotebook(newPath, kids[0].path, true)
      } else {
        const last = kids[kids.length - 1]
        if (pathEq(last.path, newPath)) return
        await reorderNotebook(newPath, last.path, false)
      }
    }
  } catch (err) {
    console.error(err)
  }
}

/** 一级下子列表：二级文件夹拖入时始终允许为有效放置区（子项上的细粒度由 notebook-item 处理） */
function onGroupChildrenDragOver(group: NoteGroup, e: DragEvent) {
  if (!dndEnabled()) return
  const d = dragPayload.value
  if (!d || d.kind !== 'notebook') return
  const cur = e.currentTarget as Node
  const t = e.target as Node
  if (!cur.contains(t)) return
  e.preventDefault()
  e.dataTransfer!.dropEffect = 'move'
  const hitNb = (e.target as HTMLElement).closest?.('.notebook-item')
  if (!hitNb) {
    treeDropSlot.value = { zone: 'l2', groupId: group.id, anchorPath: DROP_END, before: false }
  }
}

async function onGroupChildrenDrop(group: NoteGroup, e: DragEvent) {
  const cur = e.currentTarget as HTMLElement
  if (!cur.contains(e.target as Node)) return
  if ((e.target as HTMLElement).closest?.('.notebook-item')) return
  e.preventDefault()
  const d = dragPayload.value
  clearDragState()
  if (!d || d.kind !== 'notebook') return
  try {
    if (pathEq(d.groupPath, group.path)) {
      const nbs = group.children || []
      if (nbs.length === 0) return
      const last = nbs[nbs.length - 1]
      if (pathEq(d.path, last.path)) return
      await reorderNotebook(d.path, last.path, false)
      return
    }
    const newPath = await moveNotebookToGroup(d.path, group.path)
    const fresh = state.noteGroups.find((g) => pathEq(g.path, group.path))
    const kids = fresh?.children || []
    if (kids.length > 1) {
      const last = kids[kids.length - 1]
      if (!pathEq(last.path, newPath)) {
        await reorderNotebook(newPath, last.path, false)
      }
    }
  } catch (err) {
    console.error(err)
  }
}

function onGroupChildrenDragLeave(_group: NoteGroup, e: DragEvent) {
  const rel = e.relatedTarget as Node | null
  const cur = e.currentTarget as Node
  slotClearIfLeave(cur, rel)
}

function onNotebookZoneDragOver(notebook: Notebook, group: NoteGroup, e: DragEvent) {
  if (!dndEnabled()) return
  const d = dragPayload.value
  if (!d) {
    e.dataTransfer!.dropEffect = 'none'
    treeDropSlot.value = null
    return
  }
  if (d.kind === 'group') {
    e.dataTransfer!.dropEffect = 'none'
    treeDropSlot.value = null
    return
  }
  if (d.kind === 'notebook') {
    if (pathEq(d.path, notebook.path)) {
      e.dataTransfer!.dropEffect = 'none'
      return
    }
    e.preventDefault()
    e.dataTransfer!.dropEffect = 'move'
    const zone = e.currentTarget as HTMLElement
    const header = zone.querySelector('.notebook-header') as HTMLElement | null
    treeDropSlot.value = {
      zone: 'l2',
      groupId: group.id,
      anchorPath: notebook.path,
      before: dropInsertBefore(e, header ?? zone)
    }
    return
  }
  if (d.kind === 'note') {
    const srcNb = findSourceNotebookPathForNote(d.path)
    if (!srcNb) {
      e.dataTransfer!.dropEffect = 'none'
      return
    }
    e.preventDefault()
    e.dataTransfer!.dropEffect = 'move'
    treeDropSlot.value = { zone: 'l3', notebookPath: notebook.path, anchorPath: DROP_END, before: false }
    return
  }
  e.dataTransfer!.dropEffect = 'none'
}

function findSourceNotebookPathForNote(notePath: string): string | null {
  const p = notePath.replace(/\\/g, '/')
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      const base = nb.path.replace(/\\/g, '/')
      if (p.startsWith(base + '/')) return nb.path
    }
  }
  return null
}

function onNotebookZoneDragLeave(notebook: Notebook, e: DragEvent) {
  const rel = e.relatedTarget as Node | null
  const cur = e.currentTarget as Node
  if (rel && cur.contains(rel)) return
  const s = treeDropSlot.value
  if (s?.zone === 'l2' && pathEq(s.anchorPath, notebook.path)) treeDropSlot.value = null
  if (s?.zone === 'l3' && pathEq(s.notebookPath, notebook.path)) treeDropSlot.value = null
}

async function onNotebookZoneDrop(notebook: Notebook, group: NoteGroup, e: DragEvent) {
  e.preventDefault()
  const d = dragPayload.value
  const zone = e.currentTarget as HTMLElement
  if (d?.kind === 'notebook') {
    const header = zone.querySelector('.notebook-header') as HTMLElement | null
    const before = dropInsertBefore(e, header ?? zone)
    clearDragState()
    if (!d || pathEq(d.path, notebook.path)) return
    try {
      if (pathEq(d.groupPath, group.path)) {
        await reorderNotebook(d.path, notebook.path, before)
      } else {
        const newPath = await moveNotebookToGroup(d.path, group.path)
        await reorderNotebook(newPath, notebook.path, before)
      }
    } catch (err) {
      console.error(err)
    }
    return
  }
  if (d?.kind === 'note') {
    const srcNb = findSourceNotebookPathForNote(d.path)
    const hitNote = (e.target as HTMLElement).closest('.note-item')
    clearDragState()
    if (!d || !srcNb) return
    if (pathEq(srcNb, notebook.path)) {
      if (hitNote) return
      const notes = notebook.children || []
      if (notes.length === 0) return
      const last = notes[notes.length - 1]
      if (pathEq(d.path, last.path)) return
      try {
        await reorderNote(d.path, last.path, false)
      } catch (err) {
        console.error(err)
      }
      return
    }
    const hdr = zone.querySelector('.notebook-header') as HTMLElement | null
    const beforeFirst = hdr ? dropInsertBefore(e, hdr) : true
    try {
      const newPath = await moveNoteToNotebook(d.path, notebook.path)
      const fresh = state.noteGroups.flatMap((g) => g.children || []).find((nb) => pathEq(nb.path, notebook.path))
      const list = fresh?.children || []
      if (list.length === 0) return
      const anchor = beforeFirst ? list[0] : list[list.length - 1]
      if (pathEq(anchor.path, newPath)) return
      await reorderNote(newPath, anchor.path, beforeFirst)
    } catch (err) {
      console.error(err)
    }
    return
  }
}

function onNotesListDragOver(notebook: Notebook, e: DragEvent) {
  if (!dndEnabled()) return
  const d = dragPayload.value
  if (!d || d.kind !== 'note') return
  const srcNb = findSourceNotebookPathForNote(d.path)
  if (!srcNb) return
  e.preventDefault()
  e.dataTransfer!.dropEffect = 'move'
  treeDropSlot.value = { zone: 'l3', notebookPath: notebook.path, anchorPath: DROP_END, before: false }
}

async function onNotesListDrop(notebook: Notebook, e: DragEvent) {
  e.preventDefault()
  e.stopPropagation()
  const d = dragPayload.value
  clearDragState()
  if (!d || d.kind !== 'note') return
  const srcNb = findSourceNotebookPathForNote(d.path)
  if (!srcNb) return
  if (!pathEq(srcNb, notebook.path)) {
    try {
      await moveNoteToNotebook(d.path, notebook.path)
    } catch (err) {
      console.error(err)
    }
    return
  }
  const notes = notebook.children || []
  if (notes.length === 0) return
  const last = notes[notes.length - 1]
  if (pathEq(d.path, last.path)) return
  try {
    await reorderNote(d.path, last.path, false)
  } catch (err) {
    console.error(err)
  }
}

function onNoteItemDragOver(note: Note, notebook: Notebook, e: DragEvent) {
  if (!dndEnabled()) return
  const d = dragPayload.value
  if (!d) return
  if (d.kind === 'notebook' || d.kind === 'group') {
    e.dataTransfer!.dropEffect = 'none'
    return
  }
  if (d.kind !== 'note') return
  const srcNb = findSourceNotebookPathForNote(d.path)
  if (!srcNb) return
  if (pathEq(d.path, note.path)) {
    e.dataTransfer!.dropEffect = 'none'
    return
  }
  e.preventDefault()
  e.stopPropagation()
  e.dataTransfer!.dropEffect = 'move'
  const el = e.currentTarget as HTMLElement
  const before = dropInsertBefore(e, el)
  treeDropSlot.value = { zone: 'l3', notebookPath: notebook.path, anchorPath: note.path, before }
}

function onNoteItemDragLeave(note: Note, e: DragEvent) {
  const rel = e.relatedTarget as Node | null
  const cur = e.currentTarget as Node
  if (rel && cur.contains(rel)) return
  const s = treeDropSlot.value
  if (s?.zone === 'l3' && pathEq(s.anchorPath, note.path)) {
    treeDropSlot.value = null
  }
}

async function onNoteItemDrop(note: Note, notebook: Notebook, e: DragEvent) {
  e.preventDefault()
  e.stopPropagation()
  const d = dragPayload.value
  const el = e.currentTarget as HTMLElement
  const before = dropInsertBefore(e, el)
  clearDragState()
  if (!d || d.kind !== 'note') return
  const srcNb = findSourceNotebookPathForNote(d.path)
  if (!srcNb) return
  if (pathEq(d.path, note.path)) return
  try {
    if (pathEq(srcNb, notebook.path)) {
      await reorderNote(d.path, note.path, before)
    } else {
      const newPath = await moveNoteToNotebook(d.path, notebook.path)
      if (pathEq(newPath, note.path)) return
      await reorderNote(newPath, note.path, before)
    }
  } catch (err) {
    console.error(err)
  }
}

function showPlaceholderL1Before(groupId: string): boolean {
  const s = treeDropSlot.value
  return s !== null && s.zone === 'l1' && s.anchorId === groupId && s.before
}

function showPlaceholderL1After(groupId: string): boolean {
  const s = treeDropSlot.value
  return s !== null && s.zone === 'l1' && s.anchorId === groupId && !s.before
}

function showPlaceholderL2Head(groupId: string): boolean {
  const s = treeDropSlot.value
  return s !== null && s.zone === 'l2' && s.groupId === groupId && pathEq(s.anchorPath, DROP_HEAD) && s.before
}

function showPlaceholderL2BeforeNotebook(groupId: string, notebookPath: string): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l2' &&
    s.groupId === groupId &&
    pathEq(s.anchorPath, notebookPath) &&
    s.before
  )
}

function showPlaceholderL2AfterNotebook(groupId: string, notebookPath: string): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l2' &&
    s.groupId === groupId &&
    pathEq(s.anchorPath, notebookPath) &&
    !s.before
  )
}

function showPlaceholderL2End(groupId: string, nbi: number, len: number): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l2' &&
    s.groupId === groupId &&
    pathEq(s.anchorPath, DROP_END) &&
    !s.before &&
    nbi === len - 1 &&
    len > 0
  )
}

function showPlaceholderL3Before(notebookPath: string, notePath: string): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l3' &&
    pathEq(s.notebookPath, notebookPath) &&
    pathEq(s.anchorPath, notePath) &&
    s.before
  )
}

function showPlaceholderL3After(notebookPath: string, notePath: string): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l3' &&
    pathEq(s.notebookPath, notebookPath) &&
    pathEq(s.anchorPath, notePath) &&
    !s.before
  )
}

function showPlaceholderL3End(notebookPath: string, ni: number, len: number): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l3' &&
    pathEq(s.notebookPath, notebookPath) &&
    pathEq(s.anchorPath, DROP_END) &&
    !s.before &&
    ni === len - 1 &&
    len > 0
  )
}

function groupRowDropActive(group: NoteGroup): boolean {
  const d = dragPayload.value
  const s = treeDropSlot.value
  if (!d || !s) return false
  if (d.kind === 'group' && s.zone === 'l1' && s.anchorId === group.id) return true
  if (d.kind === 'notebook' && s.zone === 'l2' && s.groupId === group.id) return true
  return false
}

function notebookRowDropActive(groupId: string, notebookPath: string): boolean {
  const s = treeDropSlot.value
  return s !== null && s.zone === 'l2' && s.groupId === groupId && pathEq(s.anchorPath, notebookPath)
}

function noteRowDropActive(notebookPath: string, notePath: string): boolean {
  const s = treeDropSlot.value
  return (
    s !== null &&
    s.zone === 'l3' &&
    pathEq(s.notebookPath, notebookPath) &&
    pathEq(s.anchorPath, notePath)
  )
}

function onNotesListDragLeave(notebook: Notebook, e: DragEvent) {
  const rel = e.relatedTarget as Node | null
  const cur = e.currentTarget as Node
  if (rel && cur.contains(rel)) return
  const s = treeDropSlot.value
  if (s?.zone === 'l3' && pathEq(s.notebookPath, notebook.path)) treeDropSlot.value = null
}

// 切换主题
function toggleTheme() {
  const newTheme = state.theme === 'dark' ? 'light' : 'dark'
  setTheme(newTheme)
}

let searchExpandDebounce: ReturnType<typeof setTimeout> | null = null
watch(
  () => searchQuery.value.trim(),
  (q) => {
    if (searchExpandDebounce) clearTimeout(searchExpandDebounce)
    searchExpandDebounce = setTimeout(() => {
      searchExpandDebounce = null
      if (q) {
        for (const g of state.noteGroups) {
          g.isExpanded = true
          for (const nb of g.children || []) {
            nb.isExpanded = true
          }
        }
      } else {
        reapplyPersistedSidebarExpand()
      }
    }, 280)
  }
)

function onWindowDragEnd() {
  clearDragState()
}

function onWindowBeforeUnload() {
  persistSidebarExpandedState()
}

onMounted(() => {
  registerPrimaryNewNoteHandler(onFig1PrimaryCreate)
  treeIndentPx.value = readTreeIndentFromStorage()
  window.addEventListener('dragend', onWindowDragEnd)
  window.addEventListener('beforeunload', onWindowBeforeUnload)
  void loadNotebooks()
    .then(() => {
      if (state.noteGroups.length === 1) {
        lastFocusedGroupPath.value = state.noteGroups[0].path
      }
    })
    .catch((e) => {
      console.error('加载笔记树失败:', e)
      window.alert('加载笔记目录失败：' + (e instanceof Error ? e.message : String(e)))
    })
})

onUnmounted(() => {
  registerPrimaryNewNoteHandler(null)
  if (searchExpandDebounce) {
    clearTimeout(searchExpandDebounce)
    searchExpandDebounce = null
  }
  window.removeEventListener('beforeunload', onWindowBeforeUnload)
  window.removeEventListener('dragend', onWindowDragEnd)
  document.removeEventListener('mousemove', onTreeIndentMouseMove, true)
  document.removeEventListener('mouseup', onTreeIndentMouseUp, true)
  unbindContextMenuCloser()
})

// 左侧已取消笔记条目渲染，以下函数暂不参与模板事件，但保留以便后续复用。
void [
  onTreeIndentMouseDown,
  handleNoteClick,
  openNoteContextMenu,
  onReorderArrowNoteUp,
  onReorderArrowNoteDown,
  formatDate,
  onNoteDragStart,
  onNotesListDragOver,
  onNotesListDrop,
  onNoteItemDragOver,
  onNoteItemDragLeave,
  onNoteItemDrop,
  showPlaceholderL3Before,
  showPlaceholderL3After,
  showPlaceholderL3End,
  noteRowDropActive,
  onNotesListDragLeave
]
</script>

<template>
  <!-- 单根包裹：避免多根 + Teleport 在父级 flex 下产生占位节点导致布局/交互异常 -->
  <div class="sidebar-root">
  <aside class="sidebar">
    <!-- 顶部工具栏 -->
    <div class="sidebar-toolbar sidebar-toolbar--fig1">
      <div class="toolbar-header">
        <h2 class="app-title">
          <span class="logo-icon" aria-hidden="true">
            <svg class="logo-icon-svg" width="18" height="18" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
              <path
                d="M5.25 4.75c0-.69.56-1.25 1.25-1.25h5.25A2.75 2.75 0 0 1 13.5 6.25v14c0 .14-.01.27-.04.4-.21 1.1-1.2 1.85-2.31 1.85H6.5c-.69 0-1.25-.56-1.25-1.25V4.75Z"
                stroke="currentColor"
                stroke-width="1.35"
                stroke-linejoin="round"
              />
              <path
                d="M12.5 3.5h5.75c.69 0 1.25.56 1.25 1.25v15.5c0 .69-.56 1.25-1.25 1.25h-5.25a2.25 2.25 0 0 1-2.25-2.25V5.75a2.25 2.25 0 0 1 2.25-2.25Z"
                stroke="currentColor"
                stroke-width="1.35"
                stroke-linejoin="round"
              />
              <path d="M12.5 6.25V19" stroke="currentColor" stroke-width="1.2" stroke-opacity="0.35" />
              <path d="M15.25 8.25h4" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-opacity="0.4" />
              <path d="M15.25 10.75h3.25" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-opacity="0.4" />
              <path d="M15.25 13.25h3.5" stroke="currentColor" stroke-width="1" stroke-linecap="round" stroke-opacity="0.4" />
            </svg>
          </span>
          <span>工作笔记</span>
        </h2>
        <div class="header-actions">
          <button class="btn-theme" @click="toggleTheme" :title="state.theme === 'dark' ? '切换到浅色模式' : '切换到深色模式'">
            <svg v-if="state.theme === 'dark'" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <circle cx="12" cy="12" r="5"></circle>
              <line x1="12" y1="1" x2="12" y2="3"></line>
              <line x1="12" y1="21" x2="12" y2="23"></line>
              <line x1="4.22" y1="4.22" x2="5.64" y2="5.64"></line>
              <line x1="18.36" y1="18.36" x2="19.78" y2="19.78"></line>
              <line x1="1" y1="12" x2="3" y2="12"></line>
              <line x1="21" y1="12" x2="23" y2="12"></line>
              <line x1="4.22" y1="19.78" x2="5.64" y2="18.36"></line>
              <line x1="18.36" y1="5.64" x2="19.78" y2="4.22"></line>
            </svg>
            <svg v-else width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"></path>
            </svg>
          </button>
        </div>
      </div>
      <div class="toolbar-create-stack">
        <button class="btn-new-fig1-primary" type="button" title="在默认或当前笔记本下新建一条笔记" @click="onFig1PrimaryCreate">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round">
            <line x1="12" y1="5" x2="12" y2="19"></line>
            <line x1="5" y1="12" x2="19" y2="12"></line>
          </svg>
          <span>新建笔记</span>
        </button>
        <button type="button" class="btn-new-fig1-secondary" title="新建笔记本文件夹" @click="onFig1SecondaryCreate">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path>
            <polyline points="14 2 14 8 20 8"></polyline>
            <line x1="12" y1="18" x2="12" y2="12"></line>
            <line x1="9" y1="15" x2="15" y2="15"></line>
          </svg>
          <span>新建文件夹</span>
        </button>
      </div>

      <!-- 搜索框（占位文案对齐参考图） -->
      <div class="search-box">
        <svg class="search-icon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="8"></circle>
          <path d="m21 21-4.35-4.35"></path>
        </svg>
        <input
          type="text"
          class="search-input"
          placeholder="搜索笔记 (F6)"
          v-model="searchQuery"
        />
      </div>
    </div>

    <div class="notebook-list">
      <div class="tree-container tree-container-flat">
        <div class="tree-branch tree-branch-l1">
          <div
            v-if="state.noteGroups.length === 0 && !searchQuery.trim()"
            class="empty-state empty-state--flat"
          >
            <p>暂无子文件夹</p>
            <button class="btn-text" type="button" @click="openCreateNotebookGroupModal">创建第一个子文件夹</button>
          </div>

          <template v-else>
            <div v-if="filteredNoteGroups.length === 0 && searchQuery.trim()" class="tree-search-empty">
              无匹配项，试试其他关键词
            </div>

            <div
              v-for="group in filteredNoteGroups"
              :key="group.id"
              class="tree-group-block"
            >
              <div
                v-if="showPlaceholderL1Before(group.id)"
                class="tree-drop-placeholder-line"
                aria-hidden="true"
              />
              <div
                class="tree-branch tree-branch-group tree-branch-top-level"
                :style="{ '--tree-line-offset': `${treeIndentPx}px` }"
              >
              <div
                class="tree-row tree-row-group"
                :class="{
                  active: selectedId === group.id,
                  'tree-row--drop-active': groupRowDropActive(group)
                }"
                @click="handleGroupRowClick(group)"
                @contextmenu.prevent="openGroupContextMenu($event, group)"
                @dragover="onGroupDragOver(group, $event)"
                @dragleave="onGroupDragLeave(group, $event)"
                @drop="onGroupDrop(group, $event)"
              >
                    <button
                      type="button"
                      class="expand-btn"
                      draggable="false"
                      :class="{ expanded: group.isExpanded }"
                      aria-label="展开或折叠文件夹"
                      @click.stop="toggleGroupExpanded(group)"
                    >
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                        <polyline points="9 18 15 12 9 6" />
                      </svg>
                    </button>
                    <span
                      class="tree-row-group-drag"
                      draggable="true"
                      @dragstart.stop="onGroupDragStart(group, $event)"
                    >
                    <span class="tree-svg-icon tree-svg-icon--l1" aria-hidden="true">
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M6 4h9a2 2 0 0 1 2 2v14a1 1 0 0 1-1 1H7a2 2 0 0 1-2-2V5a1 1 0 0 1 1-1z" />
                        <path d="M6 4v15a1 1 0 0 0 1 1h10" />
                      </svg>
                    </span>
                    <span
                      class="tree-row-label"
                      @dblclick.stop="openRenameGroupModal(group, $event)"
                    >{{ group.name }}</span>
                    </span>
                    <span class="tree-reorder" role="group" aria-label="调整顺序" @mousedown.stop @click.stop>
                      <button
                        type="button"
                        class="tree-reorder-btn"
                        :disabled="!canMoveGroupUp(group)"
                        title="上移"
                        aria-label="上移"
                        @click="onReorderArrowGroupUp(group, $event)"
                      >
                        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                          <polyline points="6 14 12 8 18 14" />
                        </svg>
                      </button>
                      <button
                        type="button"
                        class="tree-reorder-btn"
                        :disabled="!canMoveGroupDown(group)"
                        title="下移"
                        aria-label="下移"
                        @click="onReorderArrowGroupDown(group, $event)"
                      >
                        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                          <polyline points="6 10 12 16 18 10" />
                        </svg>
                      </button>
                    </span>
                  </div>

                  <transition name="slide">
                    <div
                      v-show="group.isExpanded"
                      class="tree-children tree-children-l1"
                      @dragover="onGroupChildrenDragOver(group, $event)"
                      @dragleave="onGroupChildrenDragLeave(group, $event)"
                      @drop="onGroupChildrenDrop(group, $event)"
                    >
                      <template v-for="(notebook, nbi) in group.children" :key="notebook.id">
                        <div
                          v-if="nbi === 0 && showPlaceholderL2Head(group.id)"
                          class="tree-drop-placeholder-line"
                          aria-hidden="true"
                        />
                        <div
                          v-if="showPlaceholderL2BeforeNotebook(group.id, notebook.path)"
                          class="tree-drop-placeholder-line"
                          aria-hidden="true"
                        />
                        <div
                        class="notebook-item"
                        :class="{
                          'tree-row--drop-active': notebookRowDropActive(group.id, notebook.path)
                        }"
                        @dragover="onNotebookZoneDragOver(notebook, group, $event)"
                        @dragleave="onNotebookZoneDragLeave(notebook, $event)"
                        @drop="onNotebookZoneDrop(notebook, group, $event)"
                      >
                        <div
                          class="notebook-header tree-row-l3"
                          draggable="true"
                          :class="{ active: selectedId === notebook.id }"
                          @dragstart.stop="onNotebookDragStart(notebook, group, $event)"
                          @click="handleNotebookRowClick(notebook)"
                          @contextmenu.prevent="openNotebookContextMenu($event, notebook)"
                        >
                          <span class="tree-svg-icon tree-svg-icon--l3 tree-svg-icon--folder" aria-hidden="true">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
                              <path d="M3 7V6a2 2 0 0 1 2-2h3.5l1.5 2H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" />
                              <path d="M3 7h18" opacity="0.35" />
                            </svg>
                          </span>
                          <span
                            class="notebook-name-wrap"
                            @click.stop="onNotebookNameClick(notebook)"
                            @dblclick.stop="openRenameNotebookModal(notebook, $event)"
                          >
                            <span class="notebook-name">{{ notebook.name }}</span>
                            <span class="notebook-count" :title="`${notebook.children.length} 条笔记`">{{
                              notebook.children.length
                            }}</span>
                          </span>
                          <span class="tree-reorder" role="group" aria-label="调整顺序" @mousedown.stop @click.stop>
                            <button
                              type="button"
                              class="tree-reorder-btn"
                              :disabled="!canMoveNotebookUp(notebook)"
                              title="上移"
                              aria-label="上移"
                              @click="onReorderArrowNotebookUp(notebook, $event)"
                            >
                              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                <polyline points="6 14 12 8 18 14" />
                              </svg>
                            </button>
                            <button
                              type="button"
                              class="tree-reorder-btn"
                              :disabled="!canMoveNotebookDown(notebook)"
                              title="下移"
                              aria-label="下移"
                              @click="onReorderArrowNotebookDown(notebook, $event)"
                            >
                              <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                                <polyline points="6 10 12 16 18 10" />
                              </svg>
                            </button>
                          </span>
                        </div>
                      </div>
                        <div
                          v-if="showPlaceholderL2AfterNotebook(group.id, notebook.path)"
                          class="tree-drop-placeholder-line"
                          aria-hidden="true"
                        />
                        <div
                          v-if="showPlaceholderL2End(group.id, nbi, (group.children || []).length)"
                          class="tree-drop-placeholder-line"
                          aria-hidden="true"
                        />
                      </template>
                    </div>
                  </transition>
                </div>
              <div
                v-if="showPlaceholderL1After(group.id)"
                class="tree-drop-placeholder-line"
                aria-hidden="true"
              />
            </div>
          </template>
        </div>
      </div>
    </div>
  </aside>

  <!-- 删除确认（Teleport 仍挂在本组件下，仅 DOM 挂载到 body） -->
  <Teleport to="body">
    <div
      v-if="deleteModal.open"
      class="np-modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-labelledby="delete-modal-title"
      @click.self="closeDeleteModal"
    >
      <div class="np-modal-dialog np-modal-dialog--sm">
        <h3 id="delete-modal-title" class="np-modal-title">确认删除</h3>
        <p class="np-modal-body">
          <template v-if="deleteModal.kind === 'group' && deleteModal.group">
            确定要删除文件夹「{{ deleteModal.group.name }}」吗？其下所有子文件夹与笔记将被永久删除，且不可恢复。
          </template>
          <template v-else-if="deleteModal.kind === 'notebook' && deleteModal.notebook">
            确定要删除子文件夹「{{ deleteModal.notebook.name }}」吗？其中的所有笔记将被永久删除，且不可恢复。
          </template>
          <template v-else-if="deleteModal.kind === 'note' && deleteModal.note">
            确定要删除笔记「{{ deleteModal.note.name }}」吗？此操作不可恢复。
          </template>
        </p>
        <div class="np-modal-actions">
          <button type="button" class="np-modal-btn np-modal-btn--secondary" @click="closeDeleteModal">取消</button>
          <button type="button" class="np-modal-btn np-modal-btn--danger" @click="confirmDelete">确认删除</button>
        </div>
      </div>
    </div>
  </Teleport>

  <!-- 重命名 -->
  <Teleport to="body">
    <div
      v-if="renameModal.open"
      class="np-modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-labelledby="rename-modal-title"
      @click.self="closeRenameModal"
    >
      <div class="np-modal-dialog np-modal-dialog--sm">
        <h3 id="rename-modal-title" class="np-modal-title">
          {{
            renameModal.kind === 'group'
              ? '重命名文件夹'
              : renameModal.kind === 'notebook'
                ? '重命名子文件夹'
                : '重命名笔记'
          }}
        </h3>
        <div class="np-modal-body">
          <label class="np-modal-label" for="rename-input">名称</label>
          <input
            id="rename-input"
            v-model="renameInputValue"
            type="text"
            class="np-modal-input"
            maxlength="200"
            autocomplete="off"
            @keydown.enter.prevent="confirmRename"
          />
        </div>
        <div class="np-modal-actions">
          <button type="button" class="np-modal-btn np-modal-btn--secondary" @click="closeRenameModal">取消</button>
          <button type="button" class="np-modal-btn np-modal-btn--primary" @click="confirmRename">确认</button>
        </div>
      </div>
    </div>
  </Teleport>

  <!-- 新建（名称弹窗） -->
  <Teleport to="body">
    <div
      v-if="createItemModal.open"
      class="np-modal-overlay"
      role="dialog"
      aria-modal="true"
      aria-labelledby="create-item-modal-title"
      @click.self="closeCreateItemModal"
    >
      <div class="np-modal-dialog np-modal-dialog--sm">
        <h3 id="create-item-modal-title" class="np-modal-title">
          {{
            createItemModal.kind === 'notebook_group'
              ? '新建子文件夹'
              : createItemModal.kind === 'inner_folder'
                ? '新建子文件夹'
                : '新建笔记'
          }}
        </h3>
        <div class="np-modal-body">
          <label class="np-modal-label" for="create-item-input">名称</label>
          <input
            id="create-item-input"
            v-model="createInputValue"
            type="text"
            class="np-modal-input"
            maxlength="200"
            autocomplete="off"
            @keydown.enter.prevent="confirmCreateItem"
          />
        </div>
        <div class="np-modal-actions">
          <button type="button" class="np-modal-btn np-modal-btn--secondary" @click="closeCreateItemModal">取消</button>
          <button type="button" class="np-modal-btn np-modal-btn--primary" @click="confirmCreateItem">确认</button>
        </div>
      </div>
    </div>
  </Teleport>

  <!-- 树形右键菜单 -->
  <Teleport to="body">
    <ul
      v-if="contextMenu.open"
      class="np-ctx-menu"
      role="menu"
      :style="{ left: contextMenu.x + 'px', top: contextMenu.y + 'px', minWidth: CTX_MENU_W + 'px' }"
      @mousedown.stop
    >
      <template v-if="contextMenu.kind === 'group'">
        <li
          role="menuitem"
          class="np-ctx-item"
          :class="{ 'np-ctx-item--disabled': !canMoveGroupUp(contextMenu.group) }"
          @click="onCtxMoveGroupUp"
        >
          上移（排到更前）
        </li>
        <li
          role="menuitem"
          class="np-ctx-item"
          :class="{ 'np-ctx-item--disabled': !canMoveGroupDown(contextMenu.group) }"
          @click="onCtxMoveGroupDown"
        >
          下移（排到更后）
        </li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item" @click="onCtxNewInnerFolder">新建子文件夹…</li>
        <li role="menuitem" class="np-ctx-item" @click="onCtxRenameGroup">重命名文件夹…</li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item" @click="onCtxRevealGroup">在资源管理器中显示</li>
        <li role="menuitem" class="np-ctx-item" @click="onCtxExportGroup">导出文件夹…</li>
        <li role="menuitem" class="np-ctx-item np-ctx-item--danger" @click="onCtxDeleteGroup">删除文件夹…</li>
      </template>
      <template v-else-if="contextMenu.kind === 'notebook'">
        <li
          role="menuitem"
          class="np-ctx-item"
          :class="{ 'np-ctx-item--disabled': !canMoveNotebookUp(contextMenu.notebook) }"
          @click="onCtxMoveNotebookUp"
        >
          上移（排到更前）
        </li>
        <li
          role="menuitem"
          class="np-ctx-item"
          :class="{ 'np-ctx-item--disabled': !canMoveNotebookDown(contextMenu.notebook) }"
          @click="onCtxMoveNotebookDown"
        >
          下移（排到更后）
        </li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item" @click="onCtxNewNote">新建笔记…</li>
        <li role="menuitem" class="np-ctx-item" @click="onCtxRenameNotebook">重命名子文件夹…</li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item" @click="onCtxRevealNotebook">在资源管理器中显示</li>
        <li role="menuitem" class="np-ctx-item" @click="onCtxExportNotebook">导出子文件夹…</li>
        <li role="menuitem" class="np-ctx-item np-ctx-item--danger" @click="onCtxDeleteNotebook">删除子文件夹…</li>
      </template>
      <template v-else-if="contextMenu.kind === 'note'">
        <li
          role="menuitem"
          class="np-ctx-item"
          :class="{ 'np-ctx-item--disabled': !canMoveNoteUp(contextMenu.note) }"
          @click="onCtxMoveNoteUp"
        >
          上移（排到更前）
        </li>
        <li
          role="menuitem"
          class="np-ctx-item"
          :class="{ 'np-ctx-item--disabled': !canMoveNoteDown(contextMenu.note) }"
          @click="onCtxMoveNoteDown"
        >
          下移（排到更后）
        </li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item" @click="onCtxRenameNote">重命名笔记…</li>
        <li class="np-ctx-sep" aria-hidden="true" />
        <li role="menuitem" class="np-ctx-item" @click="onCtxRevealNote">在资源管理器中显示</li>
        <li role="menuitem" class="np-ctx-item" @click="onCtxExportNote">导出笔记…</li>
        <li role="menuitem" class="np-ctx-item np-ctx-item--danger" @click="onCtxDeleteNote">删除笔记…</li>
      </template>
    </ul>
  </Teleport>
  </div>
</template>

<style scoped>
/* 侧栏外层：与 Editor 并列时占固定宽、不参与多根碎片布局 */
.sidebar-root {
  width: 100%;
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

/* ========================================
   侧边栏 - 精致现代风格
   ======================================== */

.sidebar {
  flex: 1;
  min-height: 0;
  width: 100%;
  min-width: 228px;
  height: 100%;
  background: var(--sidebar-bg);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  /* 树选中态：略提亮背景 + 高亮文字，避免与深色底融在一起 */
  --tree-active-bg: rgba(88, 166, 255, 0.28);
  --tree-active-label: #dbefff;
}

/* ========================================
   顶部工具栏
   ======================================== */

.sidebar-toolbar {
  padding: var(--spacing-lg);
  padding-bottom: var(--spacing-md);
  border-bottom: 1px solid var(--border-color);
  background: var(--toolbar-bg);
  flex-shrink: 0;
}

.toolbar-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: var(--spacing-sm);
  min-width: 0;
}

.app-title {
  display: flex;
  align-items: center;
  gap: var(--spacing-sm);
  min-width: 0;
  flex: 1;
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
  letter-spacing: -0.25px;
}

.app-title > span:last-of-type {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.logo-icon {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.25));
  transition: color var(--transition-fast), transform var(--transition-fast);
}

.logo-icon-svg {
  display: block;
}

.app-title:hover .logo-icon {
  color: var(--primary-color);
  transform: translateY(-0.5px);
}

/* 头部操作区 */
.header-actions {
  display: flex;
  align-items: center;
  gap: var(--spacing-sm);
  flex-shrink: 0;
}

/* 主题切换按钮 */
.btn-theme {
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--bg-tertiary);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  cursor: pointer;
  transition: all var(--transition-fast);
}

.btn-theme:hover {
  background: var(--hover-bg);
  border-color: var(--primary-color);
  color: var(--primary-color);
  transform: rotate(15deg) scale(1.1);
}

.btn-theme:active {
  transform: rotate(15deg) scale(0.95);
}

/* 图1 顶栏：紧凑布局，圆角 8px，主按钮绿色略降对比 */
.sidebar-toolbar.sidebar-toolbar--fig1 {
  padding: 8px 10px 10px;
}

.sidebar-toolbar--fig1 .toolbar-header {
  margin-bottom: 6px;
  min-height: 40px;
  height: 40px;
}

.sidebar-toolbar--fig1 .app-title {
  font-size: 14px;
  font-weight: 600;
  gap: 6px;
  letter-spacing: -0.2px;
}

.sidebar-toolbar--fig1 .logo-icon-svg {
  width: 18px;
  height: 18px;
}

.sidebar-toolbar--fig1 .btn-theme {
  width: 30px;
  height: 30px;
  border-radius: 8px;
}

.sidebar-toolbar--fig1 .btn-theme:hover {
  transform: rotate(12deg) scale(1.05);
}

.toolbar-create-stack {
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 100%;
  margin-bottom: var(--spacing-md);
}

.sidebar-toolbar--fig1 .toolbar-create-stack {
  gap: 6px;
  margin-bottom: 6px;
}

.btn-new-fig1-primary {
  width: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 12px 16px;
  border: none;
  border-radius: 8px;
  font-size: 15px;
  font-weight: 700;
  color: #fff;
  cursor: pointer;
  background: linear-gradient(180deg, #34d399 0%, #16a34a 100%);
  box-shadow: 0 2px 0 rgba(0, 0, 0, 0.18), 0 6px 16px rgba(22, 163, 74, 0.35);
  transition: transform var(--transition-fast), box-shadow var(--transition-fast), filter var(--transition-fast);
}

.sidebar-toolbar--fig1 .btn-new-fig1-primary {
  height: 38px;
  padding: 0 12px;
  font-size: 13px;
  font-weight: 600;
  gap: 6px;
  background: linear-gradient(180deg, #2d9a6c 0%, #21764f 100%);
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2), 0 2px 8px rgba(0, 0, 0, 0.12);
}

.btn-new-fig1-primary:hover {
  filter: brightness(1.06);
  transform: translateY(-1px);
  box-shadow: 0 2px 0 rgba(0, 0, 0, 0.2), 0 8px 22px rgba(22, 163, 74, 0.45);
}

.sidebar-toolbar--fig1 .btn-new-fig1-primary:hover {
  transform: translateY(-0.5px);
  filter: brightness(1.05);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.22), 0 3px 10px rgba(33, 118, 79, 0.18);
}

.btn-new-fig1-primary:active {
  transform: translateY(0);
  filter: brightness(0.97);
}

.btn-new-fig1-secondary {
  width: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 9px 14px;
  border-radius: 8px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-secondary);
  background: transparent;
  border: 1px solid var(--border-color);
  cursor: pointer;
  transition: background var(--transition-fast), border-color var(--transition-fast), color var(--transition-fast);
}

.sidebar-toolbar--fig1 .btn-new-fig1-secondary {
  height: 38px;
  padding: 0 12px;
  font-size: 13px;
  font-weight: 500;
  gap: 6px;
  background: rgba(255, 255, 255, 0.04);
  border-color: rgba(255, 255, 255, 0.12);
}

[data-theme='light'] .sidebar-toolbar--fig1 .btn-new-fig1-secondary {
  background: rgba(0, 0, 0, 0.02);
  border-color: var(--border-color);
}

.btn-new-fig1-secondary:hover {
  background: var(--hover-bg);
  color: var(--text-primary);
  border-color: var(--text-tertiary);
}

/* ========================================
   搜索框
   ======================================== */

.search-box {
  position: relative;
}

.search-icon {
  position: absolute;
  left: 12px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--text-tertiary);
  transition: color var(--transition-fast);
  pointer-events: none;
}

.sidebar-toolbar--fig1 .search-icon {
  left: 10px;
}

.search-input {
  width: 100%;
  padding: 10px 12px 10px 38px;
  background: var(--input-bg);
  border: 1px solid var(--border-color);
  border-radius: var(--radius-lg);
  font-size: 13px;
  color: var(--text-primary);
  transition: all var(--transition-fast);
  outline: none;
}

.sidebar-toolbar--fig1 .search-input {
  height: 36px;
  padding: 0 10px 0 32px;
  font-size: 12px;
  line-height: 1.35;
  border-radius: 8px;
  box-sizing: border-box;
}

.search-input:hover {
  border-color: var(--text-tertiary);
}

.search-input:focus {
  border-color: var(--primary-color);
  box-shadow: 0 0 0 3px var(--primary-light);
}

.sidebar-toolbar--fig1 .search-input:focus {
  box-shadow: 0 0 0 2px var(--primary-light);
}

.search-input:focus + .search-icon,
.search-box:focus-within .search-icon {
  color: var(--primary-color);
}

.search-input::placeholder {
  color: var(--text-placeholder);
  transition: color var(--transition-fast);
}

.search-input:focus::placeholder {
  color: var(--text-tertiary);
}

/* ========================================
   笔记本列表头部
   ======================================== */

.notebook-list {
  flex: 1;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}

.section-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--spacing-md) var(--spacing-lg);
  border-bottom: 1px solid var(--border-light);
  background: linear-gradient(to right, transparent, var(--bg-secondary), transparent);
}

.section-title {
  font-size: 11px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 1px;
  color: var(--text-secondary);
}

.btn-icon-small {
  width: 28px;
  height: 28px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  border: none;
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  cursor: pointer;
  transition: all var(--transition-fast);
}

.btn-icon-small:hover {
  background: var(--hover-bg);
  color: var(--primary-color);
  transform: scale(1.1);
}

.btn-icon-small:active {
  transform: scale(0.95);
}

/* ========================================
   树形容器
   ======================================== */

.tree-container {
  flex: 1;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 6px 8px 8px;
  padding-right: 4px;
  --sidebar-level-step: 20px;
}

/* ---------- 四层树：L1 组 / L2 分区 / L3 笔记本 / L4 笔记 ---------- */

.tree-branch-l1 {
  margin-bottom: var(--spacing-xs);
}

.tree-row {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 9px 10px 9px 4px;
  border-radius: var(--radius-md);
  cursor: pointer;
  user-select: none;
  min-width: 0;
  transition: background var(--transition-fast);
}

.tree-row:hover {
  background: var(--hover-bg);
}

.tree-row-label {
  flex: 1;
  min-width: 0;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tree-reorder {
  display: flex;
  flex-shrink: 0;
  align-items: center;
  gap: 0;
  margin-left: auto;
  padding-left: 4px;
  opacity: 0.5;
  transition: opacity var(--transition-fast);
}

.tree-row-group:hover .tree-reorder,
.notebook-header:hover .tree-reorder,
.note-item:hover .tree-reorder {
  opacity: 1;
}

.tree-reorder-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  padding: 0;
  border: none;
  border-radius: 4px;
  background: transparent;
  color: var(--text-tertiary);
  cursor: pointer;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.tree-reorder-btn:hover:not(:disabled) {
  background: var(--hover-bg);
  color: var(--text-primary);
}

.tree-reorder-btn:disabled {
  opacity: 0.22;
  cursor: not-allowed;
}

.tree-reorder-btn svg {
  display: block;
}

/* 任意子列表容器：防止 flex 子项撑出横向滚动 */
.tree-children {
  min-width: 0;
  box-sizing: border-box;
}

.tree-children-root {
  padding-left: var(--sidebar-level-step);
}

.tree-children-l1 {
  padding-left: var(--sidebar-level-step);
}

.tree-children-l2 {
  padding-left: var(--sidebar-level-step);
  min-width: 0;
  box-sizing: border-box;
}

.empty-state--flat {
  padding: 12px 8px 16px;
  text-align: center;
}

.tree-container-flat .tree-branch-top-level {
  margin-left: 0;
}

.tree-drop-target {
  outline: 2px dashed var(--primary-color);
  outline-offset: 1px;
  border-radius: var(--radius-md);
}

.tree-group-block {
  display: block;
}

.tree-row-group-drag {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1;
  min-width: 0;
  cursor: grab;
}

.tree-row-group-drag:active {
  cursor: grabbing;
}

.tree-drop-placeholder-line {
  height: 3px;
  margin: 2px 8px 4px;
  border-radius: 2px;
  background: linear-gradient(90deg, transparent, var(--primary-color), transparent);
  box-shadow: 0 0 8px var(--primary-glow);
  pointer-events: none;
}

.tree-row--drop-active {
  outline: 2px solid var(--primary-color);
  outline-offset: 1px;
  border-radius: var(--radius-md);
}

.tree-search-empty {
  padding: 16px 12px 12px;
  font-size: 12px;
  color: var(--text-tertiary);
  text-align: center;
  line-height: 1.5;
}

.tree-svg-icon {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  color: var(--text-secondary);
  transition: color var(--transition-fast), transform var(--transition-fast);
}

.tree-svg-icon svg {
  width: 18px;
  height: 18px;
  display: block;
}

.tree-row:hover .tree-svg-icon {
  color: var(--text-primary);
}

.tree-svg-icon--l2 {
  opacity: 0.95;
}

.tree-row-group {
  position: relative;
}

.tree-row-group.active {
  background: var(--tree-active-bg, var(--active-bg));
  box-shadow: inset 3px 0 0 var(--primary-color);
}

.tree-row-group.active .tree-row-label {
  color: var(--tree-active-label, var(--primary-color));
  font-weight: 600;
}

.tree-row-group.active .tree-svg-icon {
  color: var(--tree-active-label, var(--primary-color));
}

/* ---------- 层级视觉：图标形态、色阶、字重（子列表缩进仍用 --sidebar-level-step）---------- */

.tree-row-group .tree-svg-icon--l1 {
  color: var(--text-secondary);
}

.tree-row-group:hover .tree-svg-icon--l1 {
  color: var(--text-primary);
}

.tree-children-l1 .tree-svg-icon--l3.tree-svg-icon--folder {
  color: var(--text-tertiary);
  opacity: 0.94;
}

.tree-children-l1 .notebook-header:hover .tree-svg-icon--l3.tree-svg-icon--folder {
  color: var(--text-secondary);
  opacity: 1;
}

.tree-children-l1 .notebook-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-secondary);
}

.tree-children-l1 .notebook-header:hover .notebook-name {
  color: var(--text-primary);
}

.tree-children-l1 .notebook-count {
  color: var(--text-tertiary);
  opacity: 0.9;
}

.tree-children-l1 .notebook-header:hover .notebook-count {
  color: var(--text-secondary);
  opacity: 1;
}

/* 自定义滚动条 */
.tree-container::-webkit-scrollbar {
  width: 5px;
}

.tree-container::-webkit-scrollbar-track {
  background: transparent;
  margin: 4px;
}

.tree-container::-webkit-scrollbar-thumb {
  background: transparent;
  border-radius: var(--radius-full);
  transition: background var(--transition-fast);
}

.tree-container:hover::-webkit-scrollbar-thumb {
  background: var(--scrollbar-thumb);
}

.tree-container::-webkit-scrollbar-thumb:hover {
  background: var(--scrollbar-thumb-hover);
}

/* ========================================
   空状态
   ======================================== */

.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 48px 24px;
  color: var(--text-secondary);
  text-align: center;
  animation: fadeIn 0.5s ease;
}

.empty-state p {
  margin: 0 0 var(--spacing-md);
  font-size: 14px;
  color: var(--text-tertiary);
}

.btn-text {
  padding: 8px 16px;
  background: transparent;
  border: 1px dashed var(--border-color);
  border-radius: var(--radius-md);
  color: var(--primary-color);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: all var(--transition-fast);
}

.btn-text:hover {
  border-color: var(--primary-color);
  border-style: solid;
  background: var(--primary-light);
  transform: translateY(-1px);
}

/* ========================================
   笔记本项
   ======================================== */

.notebook-item {
  margin-bottom: var(--spacing-xs);
  animation: slideDown 0.3s ease;
  min-width: 0;
  /* 与 .notes-list 共用：竖线水平位置（由内联 --tree-line-offset 注入） */
  --notes-gutter: 14px;
  --tree-border-w: 2px;
  /* 长列表：视口外节点跳过渲染，减轻上千条笔记时的布局成本（Chromium 系） */
  content-visibility: auto;
  contain-intrinsic-size: auto 52px;
}

.notebook-header {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-top: 10px;
  padding-bottom: 10px;
  padding-right: 10px;
  /* 与树形竖线对齐：随缩进联动，默认约等于原 12px（offset=26 时）；已套在 L1/L2 之下 */
  padding-left: max(6px, calc(var(--tree-line-offset, 26px) - 14px));
  border-radius: var(--radius-md);
  cursor: pointer;
  transition: padding-left var(--transition-fast), background var(--transition-fast);
  user-select: none;
  position: relative;
  min-width: 0;
}

.notebook-header::before {
  content: '';
  position: absolute;
  left: 0;
  top: 50%;
  transform: translateY(-50%);
  width: 3px;
  height: 0;
  background: var(--primary-color);
  border-radius: 0 2px 2px 0;
  transition: height var(--transition-fast);
}

.notebook-header:hover {
  background: var(--hover-bg);
}

.notebook-header:hover::before {
  height: 20px;
}

.notebook-header.active {
  background: var(--tree-active-bg, var(--active-bg));
  box-shadow: inset 3px 0 0 var(--primary-color);
}

.notebook-header.active::before {
  height: 24px;
  opacity: 0.35;
}

/* 笔记本选中：参考图1 绿色高亮条（与外层组蓝色区分） */
.notebook-item .notebook-header.active {
  background: rgba(34, 197, 94, 0.16);
  box-shadow: inset 3px 0 0 #22c55e;
}

.notebook-header.active .notebook-name {
  color: #bbf7d0;
  font-weight: 600;
}

.notebook-header.active .notebook-count {
  color: #86efac;
  opacity: 0.95;
}

.notebook-header.active .tree-svg-icon--l3 {
  color: #4ade80;
  filter: none;
}

/* 展开按钮：仅一级组行有箭头，用略弱色与二级行区分 */
.expand-btn {
  width: 18px;
  height: 18px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  border: none;
  color: var(--text-secondary);
  cursor: pointer;
  transition: all var(--transition-fast);
  padding: 0;
  border-radius: var(--radius-sm);
}

.tree-row-group .expand-btn {
  color: var(--text-tertiary);
}

.expand-btn:hover {
  background: var(--hover-bg);
  color: var(--text-primary);
}

.expand-btn svg {
  transition: transform 0.25s cubic-bezier(0.4, 0, 0.2, 1);
}

.expand-btn.expanded svg {
  transform: rotate(90deg);
}

/* 笔记本名称 + 数量（双击名称区域重命名） */
.notebook-name-wrap {
  flex: 1 1 auto;
  min-width: 3rem;
  max-width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 20px;
  cursor: text;
}

.notebook-name {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 14px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: color var(--transition-fast);
}

.notebook-count {
  flex-shrink: 0;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.02em;
}

/* ========================================
   笔记列表
   ======================================== */

.notes-list {
  /* 在 L3 下再向右让出竖线位置，与原先视觉接近 */
  margin-left: var(--tree-line-offset, 26px);
  padding-left: var(--notes-gutter);
  border-left: var(--tree-border-w) solid var(--border-light);
  position: relative;
  transition: margin-left var(--transition-fast);
}

.tree-line-dragger {
  position: absolute;
  left: calc(var(--tree-border-w) / 2);
  top: 0;
  bottom: 0;
  width: 14px;
  transform: translateX(-50%);
  cursor: col-resize;
  z-index: 20;
  background: transparent;
  touch-action: none;
}

.tree-line-dragger:hover {
  background: rgba(59, 130, 246, 0.08);
}

.tree-line-dragger:focus-visible {
  outline: 2px solid var(--primary-color);
  outline-offset: -1px;
}

.notes-list::before {
  content: '';
  position: absolute;
  left: calc(-1 * var(--tree-border-w));
  top: 0;
  bottom: 0;
  width: var(--tree-border-w);
  background: linear-gradient(to bottom, var(--border-light), transparent);
  pointer-events: none;
}

.note-item {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 9px 10px;
  border-radius: var(--radius-md);
  cursor: pointer;
  transition: all var(--transition-fast);
  margin-bottom: 2px;
  position: relative;
  min-width: 0;
  content-visibility: auto;
  contain-intrinsic-size: auto 42px;
}

.note-item::before {
  content: '';
  position: absolute;
  left: calc(-1 * (var(--notes-gutter) + var(--tree-border-w)));
  top: 50%;
  width: 8px;
  max-width: calc(var(--notes-gutter) + var(--tree-border-w));
  height: 2px;
  background: var(--border-light);
  transform: translateY(-50%);
  transition: all var(--transition-fast);
}

.note-item:hover {
  background: var(--hover-bg);
}

.note-item:hover::before {
  background: var(--primary-color);
  width: min(12px, calc(var(--notes-gutter) + var(--tree-border-w)));
}

.note-item.active {
  background: var(--tree-active-bg, var(--active-bg));
  box-shadow: inset 3px 0 0 var(--primary-color);
}

.note-item.active::before {
  background: var(--primary-color);
  width: min(14px, calc(var(--notes-gutter) + var(--tree-border-w)));
  height: 3px;
  border-radius: 2px;
  opacity: 0.85;
}

.note-item.active .note-title {
  color: var(--tree-active-label, var(--primary-color));
  font-weight: 600;
}

.note-item.active .tree-svg-icon--l4 {
  color: var(--tree-active-label, var(--primary-color));
  filter: none;
}

.note-item:hover .tree-svg-icon--l4 {
  transform: scale(1.06);
}

.note-item.tree-row-l4 {
  padding-left: 2px;
}

/* 笔记信息：保证标题区有最小宽度，日期列不被挤没时仍优先保留标题可见 */
.note-info {
  flex: 1 1 auto;
  min-width: 2.75rem;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  gap: 2px;
}

.note-title {
  font-size: 13px;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: color var(--transition-fast);
  cursor: text;
}

.note-date {
  font-size: 11px;
  color: var(--text-tertiary);
  flex-shrink: 0;
  transition: color var(--transition-fast);
}

.note-item:hover .note-date {
  color: var(--text-secondary);
}

.note-item.active .note-date {
  color: var(--primary-color);
  opacity: 0.7;
}

/* 无笔记提示 */
.no-notes {
  padding: 16px 12px;
  text-align: center;
  color: var(--text-tertiary);
  font-size: 12px;
  font-style: italic;
  opacity: 0.8;
}

/* ========================================
   Vue 过渡动画
   ======================================== */

.slide-enter-active {
  transition: all 0.3s cubic-bezier(0.4, 0, 0.2, 1);
  max-height: 600px;
  overflow: hidden;
}

.slide-leave-active {
  transition: all 0.2s cubic-bezier(0.4, 0, 1, 1);
  max-height: 600px;
  overflow: hidden;
}

.slide-enter-from,
.slide-leave-to {
  max-height: 0;
  opacity: 0;
}

/* 与 App.vue 中 max-width:768 竖排布局一致：全宽侧栏不再保留横向 min-width */
@media (max-width: 768px) {
  .sidebar {
    min-width: 0;
  }
}

/* ========================================
   高对比度模式支持
   ======================================== */

@media (prefers-contrast: high) {
  .notebook-header.active,
  .note-item.active {
    outline: 2px solid var(--primary-color);
    outline-offset: -2px;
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

<!-- Teleport 挂载到 document.body：使用非 scoped，避免个别构建/WebView 下样式未命中 -->
<style lang="css">
.np-modal-overlay {
  position: fixed;
  inset: 0;
  z-index: 100000;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  box-sizing: border-box;
  background: rgba(0, 0, 0, 0.55);
  backdrop-filter: blur(2px);
}

.np-modal-dialog {
  width: 100%;
  max-width: 400px;
  background: var(--sidebar-bg, #0d1117);
  border: 1px solid var(--border-color, #30363d);
  border-radius: var(--radius-lg, 8px);
  box-shadow: 0 16px 48px rgba(0, 0, 0, 0.45);
  padding: 20px 22px;
  color: var(--text-primary, #e6edf3);
  box-sizing: border-box;
}

.np-modal-dialog--sm {
  max-width: 380px;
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
  line-height: 1.55;
  color: var(--text-secondary, #8b949e);
}

.np-modal-body p {
  margin: 0;
}

.np-modal-label {
  display: block;
  margin-bottom: 8px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary, #8b949e);
}

.np-modal-input {
  width: 100%;
  box-sizing: border-box;
  padding: 10px 12px;
  font-size: 14px;
  color: var(--text-primary, #e6edf3);
  background: var(--input-bg, #21262d);
  border: 1px solid var(--border-color, #30363d);
  border-radius: var(--radius-md, 6px);
  outline: none;
}

.np-modal-input:focus {
  border-color: var(--primary-color, #3b82f6);
  box-shadow: 0 0 0 2px var(--primary-light, rgba(59, 130, 246, 0.15));
}

.np-modal-actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}

.np-modal-btn {
  min-width: 88px;
  padding: 8px 16px;
  font-size: 13px;
  font-weight: 600;
  border-radius: var(--radius-md, 6px);
  cursor: pointer;
  border: none;
  transition: background 0.15s ease, color 0.15s ease, transform 0.1s ease;
}

.np-modal-btn--secondary {
  background: var(--bg-tertiary, #21262d);
  color: var(--text-primary, #e6edf3);
  border: 1px solid var(--border-color, #30363d);
}

.np-modal-btn--secondary:hover {
  background: var(--hover-bg, rgba(255, 255, 255, 0.06));
}

.np-modal-btn--primary {
  background: linear-gradient(135deg, var(--primary-color, #3b82f6) 0%, var(--primary-hover, #2563eb) 100%);
  color: #fff;
}

.np-modal-btn--primary:hover {
  filter: brightness(1.06);
}

.np-modal-btn--danger {
  background: #dc2626;
  color: #fff;
}

.np-modal-btn--danger:hover {
  background: #b91c1c;
}

.np-modal-btn:active {
  transform: scale(0.98);
}

/* 侧栏树形右键菜单（Teleport → body） */
.np-ctx-menu {
  position: fixed;
  z-index: 100001;
  margin: 0;
  padding: 4px 0;
  list-style: none;
  background: var(--sidebar-bg, #0d1117);
  border: 1px solid var(--border-color, #30363d);
  border-radius: var(--radius-md, 6px);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  box-sizing: border-box;
}

.np-ctx-item {
  padding: 8px 14px;
  font-size: 13px;
  color: var(--text-primary, #e6edf3);
  cursor: pointer;
  user-select: none;
  white-space: nowrap;
}

.np-ctx-item:hover {
  background: var(--hover-bg, rgba(255, 255, 255, 0.06));
}

.np-ctx-item--danger {
  color: var(--error, #da3633);
}

.np-ctx-item--danger:hover {
  background: rgba(239, 68, 68, 0.12);
}

.np-ctx-item--disabled {
  opacity: 0.45;
  cursor: not-allowed;
  pointer-events: none;
}

.np-ctx-sep {
  height: 1px;
  margin: 4px 8px;
  background: var(--border-color, #30363d);
  list-style: none;
  padding: 0;
}
</style>
