import { reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import type { AppState, NoteGroup, Notebook, Note, SidebarSelectable } from '../types'
import {
  plainTextToTipTapHtml,
  tipTapHtmlToPlainText,
  needsTxtToHtmlMigration,
  isHtmlNotePath,
  stemFromPath
} from '../utils/richText'

const THEME_STORAGE_KEY = 'notepad-plus-plus-theme'

function readStoredTheme(): 'light' | 'dark' {
  if (typeof localStorage === 'undefined') return 'dark'
  try {
    const v = localStorage.getItem(THEME_STORAGE_KEY)
    if (v === 'light' || v === 'dark') return v
  } catch {
    /* 隐私模式等 */
  }
  return 'dark'
}

function persistTheme(theme: 'light' | 'dark') {
  if (typeof localStorage === 'undefined') return
  try {
    localStorage.setItem(THEME_STORAGE_KEY, theme)
  } catch {
    /* 忽略写入失败 */
  }
}

const initialTheme = readStoredTheme()
if (typeof document !== 'undefined') {
  document.documentElement.setAttribute('data-theme', initialTheme)
}

export const state = reactive<AppState>({
  noteGroups: [],
  selectedItem: null,
  editor: {
    currentNote: null,
    content: '',
    isDirty: false
  },
  theme: initialTheme
})

/**
 * 由 Editor 挂载时注册：在替换 `currentNote`/内容前把富文本防抖中未写入 state 的 HTML 刷入，
 * 避免切换笔记时丢字或与 `openNote` 读盘内容错乱。
 */
let editorModelFlushFn: (() => void) | null = null

export function registerEditorModelFlush(fn: (() => void) | null) {
  editorModelFlushFn = fn
}

function flushEditorModelIfAny() {
  editorModelFlushFn?.()
}

/** 由 Sidebar 注册：与侧栏「+ 新建笔记」主按钮相同逻辑 */
let primaryNewNoteHandler: (() => void) | null = null

export function registerPrimaryNewNoteHandler(fn: (() => void) | null) {
  primaryNewNoteHandler = fn
}

export function requestPrimaryNewNote() {
  if (!primaryNewNoteHandler) {
    console.warn('[notepad++] 新建笔记处理器未就绪')
    return
  }
  primaryNewNoteHandler()
}

/** 侧栏树展开状态（仅记住用户展开过的节点，默认全部收起） */
const TREE_EXPAND_KEY = 'notepad-plus-plus-sidebar-tree-expanded-v1'

function expandPathKey(p: string): string {
  return p.replace(/\\/g, '/').trim().toLowerCase()
}

export function readSidebarExpandedPaths(): { groups: Set<string>; notebooks: Set<string> } {
  if (typeof localStorage === 'undefined') {
    return { groups: new Set(), notebooks: new Set() }
  }
  try {
    const raw = localStorage.getItem(TREE_EXPAND_KEY)
    if (!raw) return { groups: new Set(), notebooks: new Set() }
    const o = JSON.parse(raw) as { groups?: string[]; notebooks?: string[] }
    return {
      groups: new Set((o.groups || []).map(expandPathKey)),
      notebooks: new Set((o.notebooks || []).map(expandPathKey))
    }
  } catch {
    return { groups: new Set(), notebooks: new Set() }
  }
}

export function persistSidebarExpandedState() {
  if (typeof localStorage === 'undefined') return
  const gs: string[] = []
  const nbs: string[] = []
  for (const g of state.noteGroups) {
    if (g.isExpanded) gs.push(g.path)
    for (const nb of g.children || []) {
      if (nb.isExpanded) nbs.push(nb.path)
    }
  }
  try {
    localStorage.setItem(TREE_EXPAND_KEY, JSON.stringify({ groups: gs, notebooks: nbs }))
  } catch {
    /* 忽略 */
  }
}

function applyPersistedExpand(groups: NoteGroup[]): NoteGroup[] {
  const { groups: gSet, notebooks: nbSet } = readSidebarExpandedPaths()
  return groups.map((g) => ({
    ...g,
    isExpanded: gSet.has(expandPathKey(g.path)),
    children: (g.children || []).map((nb) => ({
      ...nb,
      isExpanded: nbSet.has(expandPathKey(nb.path)),
      children: nb.children || []
    }))
  }))
}

/** 搜索清空后，按上次持久化状态恢复展开（不重新请求树） */
export function reapplyPersistedSidebarExpand() {
  const { groups: gSet, notebooks: nbSet } = readSidebarExpandedPaths()
  for (const g of state.noteGroups) {
    g.isExpanded = gSet.has(expandPathKey(g.path))
    for (const nb of g.children || []) {
      nb.isExpanded = nbSet.has(expandPathKey(nb.path))
    }
  }
}

export function findNotebookByPath(notebookPath: string): Notebook | undefined {
  const np = pathNorm(notebookPath.trim())
  if (!np) return undefined
  for (const g of state.noteGroups) {
    const nb = (g.children || []).find((n) => pathNorm(n.path) === np)
    if (nb) return nb
  }
  return undefined
}

/** 查找包含该笔记的笔记本文件夹（用于新建笔记、右键等） */
export function findNotebookContainingNote(notePath: string): Notebook | undefined {
  const p = notePath.replace(/\\/g, '/')
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      const base = nb.path.replace(/\\/g, '/')
      if (p.startsWith(base + '/') || p === base) {
        if (nb.children?.some((n) => n.path.replace(/\\/g, '/') === p)) return nb
      }
    }
  }
  return undefined
}

export function findNoteByPath(notePath: string): Note | undefined {
  const np = pathNorm(notePath.trim())
  if (!np) return undefined
  for (const g of state.noteGroups) {
    for (const nb of g.children || []) {
      const n = nb.children?.find((x) => pathNorm(x.path) === np)
      if (n) return n
    }
  }
  return undefined
}

// ========================================
// 树加载与创建
// ========================================

const NOTES_ROOT_UNCONFIGURED = 'NOTES_ROOT_UNCONFIGURED'

function isNotesRootUnconfiguredError(e: unknown): boolean {
  const s =
    typeof e === 'string'
      ? e
      : e && typeof e === 'object' && 'message' in e
        ? String((e as { message: unknown }).message)
        : String(e)
  return s.includes(NOTES_ROOT_UNCONFIGURED)
}

/** Windows 无 E: 且尚未选过存储目录时，弹出系统文件夹选择框并写入 Rust 配置 */
async function ensureNotesStorageRootConfigured(): Promise<void> {
  const dir = await open({
    directory: true,
    multiple: false,
    title: '请选择笔记存储文件夹（所有笔记本与笔记将保存在此文件夹内）'
  })
  const path = typeof dir === 'string' ? dir : Array.isArray(dir) ? dir[0] : null
  if (!path?.trim()) {
    throw new Error('未选择存储文件夹，已取消操作。')
  }
  await invoke('set_notes_storage_root', { path: path.trim() })
}

async function invokeWithNotesRootRetry<T>(fn: () => Promise<T>): Promise<T> {
  try {
    return await fn()
  } catch (e) {
    if (!isNotesRootUnconfiguredError(e)) throw e
    await ensureNotesStorageRootConfigured()
    return await fn()
  }
}

export async function loadNotebooks() {
  try {
    const groups = await invoke<NoteGroup[]>('load_sidebar_tree')
    state.noteGroups = applyPersistedExpand(groups)
    return state.noteGroups
  } catch (error) {
    console.error('加载笔记树失败:', error)
    throw error
  }
}

/** 顶部「新建」：第一层笔记本组 */
export async function createNotebookGroup(name: string) {
  const group = await invokeWithNotesRootRetry(() =>
    invoke<NoteGroup>('create_notebook_group', { name })
  )
  group.isExpanded = false
  state.noteGroups.push(group)
  state.noteGroups.sort((a, b) => a.name.localeCompare(b.name))
  persistSidebarExpandedState()
  return group
}

/** 在外层文件夹下新建内层笔记本文件夹（第二层） */
export async function createNotebookInGroup(groupPath: string, name: string) {
  const notebook = await invokeWithNotesRootRetry(() =>
    invoke<Notebook>('create_notebook_in_group', { groupPath, name })
  )
  notebook.isExpanded = false
  const g = state.noteGroups.find((x) => x.path === groupPath)
  if (g) {
    g.children = g.children || []
    g.children.push(notebook)
    g.children.sort((a, b) => a.name.localeCompare(b.name))
  }
  persistSidebarExpandedState()
  return notebook
}

function pathNorm(p: string) {
  return p.replace(/\\/g, '/').trim()
}

/** 将子文件夹移动到另一第一层文件夹下（整目录，含笔记与附件） */
export async function moveNotebookToGroup(notebookPath: string, targetGroupPath: string) {
  const newPath = await invoke<string>('move_notebook_to_group', { notebookPath, targetGroupPath })
  const prevSel = state.selectedItem
  const curNote = state.editor.currentNote
  const curStem = curNote ? stemFromPath(curNote.path) : ''
  await loadNotebooks()
  await refreshTreeIfCurrentNoteOrphaned()
  if (curNote && curStem) {
    const nb = findNotebookByPath(newPath)
    const n = nb?.children.find((c) => stemFromPath(c.path) === curStem || c.name === curStem)
    if (n) state.editor.currentNote = n
  }
  if (prevSel && 'path' in prevSel && pathNorm((prevSel as { path: string }).path) === pathNorm(notebookPath)) {
    const migrated = findNotebookByPath(newPath)
    if (migrated) state.selectedItem = migrated
  }
  return newPath
}

/** 笔记根下第一层文件夹之间调整显示顺序 */
export async function reorderNotebookGroup(
  groupPath: string,
  anchorGroupPath: string,
  beforeAnchor: boolean
) {
  await invoke('reorder_notebook_group', { groupPath, anchorGroupPath, beforeAnchor })
  await loadNotebooks()
}

/** 同一第一层文件夹下调整子文件夹顺序（相对锚点之前或之后） */
export async function reorderNotebook(
  notebookPath: string,
  anchorNotebookPath: string,
  beforeAnchor: boolean
) {
  await invoke('reorder_notebook', { notebookPath, anchorNotebookPath, beforeAnchor })
  await loadNotebooks()
}

/** 同一子文件夹内调整笔记顺序（相对锚点之前或之后） */
export async function reorderNote(notePath: string, anchorNotePath: string, beforeAnchor: boolean) {
  await invoke('reorder_note', { notePath, anchorNotePath, beforeAnchor })
  await loadNotebooks()
}

/** 将笔记移动到另一子文件夹下 */
export async function moveNoteToNotebook(notePath: string, targetNotebookPath: string) {
  const newPath = await invoke<string>('move_note_to_notebook', { notePath, targetNotebookPath })
  const cur = state.editor.currentNote
  const prevSel = state.selectedItem
  await loadNotebooks()
  if (cur && pathNorm(cur.path) === pathNorm(notePath)) {
    const nb = findNotebookContainingNote(newPath)
    const n = nb?.children.find((x) => pathNorm(x.path) === pathNorm(newPath))
    if (n) {
      state.editor.currentNote = n
    } else {
      await refreshTreeIfCurrentNoteOrphaned()
    }
  }
  if (prevSel && 'path' in prevSel && 'modifiedAt' in prevSel) {
    const note = prevSel as Note
    if (pathNorm(note.path) === pathNorm(notePath)) {
      const nb = findNotebookContainingNote(newPath)
      const n = nb?.children.find((x) => pathNorm(x.path) === pathNorm(newPath))
      if (n) state.selectedItem = n
    }
  }
  return newPath
}

export async function deleteNotebookGroup(path: string) {
  await invoke('delete_notebook_group', { path })
  const i = state.noteGroups.findIndex((g) => g.path === path)
  if (i > -1) state.noteGroups.splice(i, 1)
  if (state.selectedItem && 'path' in state.selectedItem && state.selectedItem.path === path) {
    state.selectedItem = null
  }
  await refreshTreeIfCurrentNoteOrphaned()
}

async function refreshTreeIfCurrentNoteOrphaned() {
  if (!state.editor.currentNote) return
  const nb = findNotebookContainingNote(state.editor.currentNote.path)
  if (!nb) {
    state.editor.currentNote = null
    state.editor.content = ''
    state.editor.isDirty = false
  }
}

export async function renameNotebookGroup(oldPath: string, newName: string) {
  const newPath = await invoke<string>('rename_notebook_group', { oldPath, newName })
  await loadNotebooks()
  state.selectedItem = null
  return newPath
}

export async function deleteNotebook(path: string) {
  try {
    await invoke('delete_notebook', { path })
    for (const g of state.noteGroups) {
      const idx = (g.children || []).findIndex((nb) => nb.path === path)
      if (idx > -1) {
        g.children!.splice(idx, 1)
        break
      }
    }
    if (state.selectedItem && 'path' in state.selectedItem && state.selectedItem.path === path) {
      state.selectedItem = null
    }
    await refreshTreeIfCurrentNoteOrphaned()
  } catch (error) {
    console.error('删除笔记本失败:', error)
    throw error
  }
}

export async function renameNotebook(oldPath: string, newName: string) {
  try {
    const newPath = await invoke<string>('rename_notebook', { oldPath, newName })
    const curNote = state.editor.currentNote
    const prevSel = state.selectedItem
    const curStem =
      curNote && curNote.path.replace(/\\/g, '/').startsWith(oldPath.replace(/\\/g, '/') + '/')
        ? stemFromPath(curNote.path)
        : ''
    await loadNotebooks()
    if (curNote && curStem) {
      const nb = findNotebookByPath(newPath)
      const n = nb?.children.find((c) => stemFromPath(c.path) === curStem || c.name === curStem)
      if (n) state.editor.currentNote = n
    }
    if (prevSel && 'path' in prevSel && pathNorm((prevSel as Notebook).path) === pathNorm(oldPath)) {
      const migrated = findNotebookByPath(newPath)
      if (migrated) state.selectedItem = migrated
    }
    return newPath
  } catch (error) {
    console.error('重命名笔记本失败:', error)
    throw error
  }
}

// ========================================
// 笔记操作
// ========================================

export function normalizeNoteStemForCreate(name: string): string {
  let s = name.trim()
  const lower = s.toLowerCase()
  if (lower.endsWith('.html')) s = s.slice(0, -5).trim()
  else if (lower.endsWith('.htm')) s = s.slice(0, -4).trim()
  return s.trim()
}

export function hasDuplicateNoteName(notebook: { children: Note[] }, name: string): boolean {
  const stem = normalizeNoteStemForCreate(name)
  if (!stem) return false
  const lower = stem.toLowerCase()
  return notebook.children.some((n) => n.name.toLowerCase() === lower)
}

export async function createNote(notebookPath: string, name: string) {
  const np = (notebookPath ?? '').trim()
  if (!np) {
    throw new Error('缺少 notebookPath，无法创建笔记')
  }
  const noteName = (name ?? '').trim()
  if (!noteName) {
    throw new Error('笔记名称不能为空')
  }
  const notebook = findNotebookByPath(np)
  if (notebook && hasDuplicateNoteName(notebook, noteName)) {
    throw new Error('该笔记本下已有同名笔记，请换一个名称')
  }
  try {
    const note = await invokeWithNotesRootRetry(() =>
      invoke<Note>('create_note', {
        notebookPath: np,
        name: noteName
      })
    )
    if (notebook) {
      notebook.children.unshift(note)
    }
    return note
  } catch (error) {
    console.error('创建笔记失败:', error)
    throw error
  }
}

export async function deleteNote(path: string) {
  try {
    await invoke('delete_note', { path })
    for (const g of state.noteGroups) {
      for (const nb of g.children || []) {
        const index = nb.children.findIndex((note) => note.path === path)
        if (index > -1) {
          nb.children.splice(index, 1)
          break
        }
      }
    }
    if (state.editor.currentNote?.path === path) {
      state.editor.currentNote = null
      state.editor.content = ''
      state.editor.isDirty = false
    }
    if (state.selectedItem && 'path' in state.selectedItem && state.selectedItem.path === path) {
      state.selectedItem = null
    }
  } catch (error) {
    console.error('删除笔记失败:', error)
    throw error
  }
}

export async function renameNote(oldPath: string, newName: string) {
  try {
    const newPath = await invoke<string>('rename_note', { oldPath, newName })
    for (const g of state.noteGroups) {
      for (const nb of g.children || []) {
        const note = nb.children.find((n) => n.path === oldPath)
        if (note) {
          note.name = newName
          note.path = newPath
          break
        }
      }
    }
    if (state.editor.currentNote?.path === oldPath) {
      state.editor.currentNote.path = newPath
      state.editor.currentNote.name = newName
    }
    return newPath
  } catch (error) {
    console.error('重命名笔记失败:', error)
    throw error
  }
}

export interface AttachmentCopyResult {
  relativePath: string
  displayName: string
}

export async function copyAttachmentToNote(notePath: string, sourcePath: string) {
  return await invoke<AttachmentCopyResult>('copy_note_attachment', { notePath, sourcePath })
}

export async function openNoteAttachment(notePath: string, relativePath: string) {
  await invoke('open_note_attachment', { notePath, relativePath })
}

export async function deleteNoteAttachment(notePath: string, relativePath: string) {
  await invoke('delete_note_attachment', { notePath, relativePath })
}

export async function openNote(note: Note) {
  if (!note.path) return
  flushEditorModelIfAny()
  let raw: string
  try {
    raw = await invoke<string>('read_file', { path: note.path })
  } catch (readErr) {
    // 用户在资源管理器中改过组/笔记本文件夹名（去掉 ID）时，侧栏仍可能带着旧绝对路径
    try {
      const fixed = await invoke<string | null>('resolve_note_file_path', { stalePath: note.path })
      if (!fixed) throw readErr
      await loadNotebooks()
      const fresh = findNoteByPath(fixed)
      if (!fresh || pathNorm(fresh.path) === pathNorm(note.path)) throw readErr
      return openNote(fresh)
    } catch (second) {
      if (second !== readErr) {
        window.alert(String(second))
      }
      console.error('打开笔记失败:', readErr)
      throw readErr
    }
  }
  try {
    const isTxt = note.path.toLowerCase().endsWith('.txt')
    const html =
      isTxt ? plainTextToTipTapHtml(raw) : raw.trim() === '' ? '<p></p>' : raw
    state.editor.currentNote = note
    state.editor.content = html
    state.editor.isDirty = false
    state.selectedItem = note
    return html
  } catch (error) {
    console.error('打开笔记失败:', error)
    throw error
  }
}

export async function saveNoteContent(path: string, content: string) {
  try {
    const lower = path.toLowerCase()
    let diskPath = path

    if (lower.endsWith('.txt')) {
      if (needsTxtToHtmlMigration(content)) {
        const newPath = await invoke<string>('migrate_txt_to_html', {
          txtPath: path,
          htmlContent: content
        })
        diskPath = newPath
        const newName = stemFromPath(newPath)
        if (state.editor.currentNote?.path === path) {
          state.editor.currentNote.path = newPath
          state.editor.currentNote.name = newName
        }
        for (const g of state.noteGroups) {
          for (const nb of g.children || []) {
            const note = nb.children.find((n) => n.path === path)
            if (note) {
              note.path = newPath
              note.name = newName
              break
            }
          }
        }
        if (state.selectedItem && 'path' in state.selectedItem && state.selectedItem.path === path) {
          state.selectedItem.path = newPath
          state.selectedItem.name = newName
        }
      } else {
        const body = tipTapHtmlToPlainText(content)
        await invoke('write_file', { path, content: body })
      }
    } else if (isHtmlNotePath(path) || lower.endsWith('.htm')) {
      await invoke('write_file', { path, content })
    } else {
      await invoke('write_file', { path, content })
    }

    const pathForDirty = diskPath
    if (state.editor.currentNote?.path === pathForDirty && state.editor.content === content) {
      state.editor.isDirty = false
    }
    if (state.editor.currentNote?.path === pathForDirty) {
      state.editor.currentNote.modifiedAt = Date.now()
    }
    for (const g of state.noteGroups) {
      for (const nb of g.children || []) {
        const note = nb.children.find((n) => n.path === pathForDirty)
        if (note) {
          note.modifiedAt = Date.now()
          break
        }
      }
    }
  } catch (error) {
    console.error('保存笔记失败:', error)
    throw error
  }
}

export function setNoteGroups(groups: NoteGroup[]) {
  state.noteGroups = applyPersistedExpand(groups)
}

export function selectItem(item: SidebarSelectable | null) {
  state.selectedItem = item
}

export function setNoteContent(content: string) {
  state.editor.content = content
  state.editor.isDirty = true
}

export function markAsClean() {
  state.editor.isDirty = false
}

export function toggleGroupExpanded(group: NoteGroup) {
  group.isExpanded = !group.isExpanded
  persistSidebarExpandedState()
}

export function toggleNotebookExpanded(notebook: Notebook) {
  notebook.isExpanded = !notebook.isExpanded
  persistSidebarExpandedState()
}

export function setTheme(theme: 'light' | 'dark') {
  state.theme = theme
  document.documentElement.setAttribute('data-theme', theme)
  persistTheme(theme)
}

export async function openExternalFile(filePath: string) {
  try {
    flushEditorModelIfAny()
    const note = await invoke<Note>('open_external_file', { path: filePath })
    const raw = await invoke<string>('read_file', { path: filePath })
    const isTxt = note.path.toLowerCase().endsWith('.txt')
    const html =
      isTxt ? plainTextToTipTapHtml(raw) : raw.trim() === '' ? '<p></p>' : raw
    state.editor.currentNote = note
    state.editor.content = html
    state.editor.isDirty = false
    state.selectedItem = note
    return { note, content: html }
  } catch (error) {
    console.error('打开外部文件失败:', error)
    throw error
  }
}
