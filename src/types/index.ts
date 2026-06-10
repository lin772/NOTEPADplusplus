// 笔记（第三层：文件）
export interface Note {
  id: string
  name: string
  path: string
  content?: string
  modifiedAt: number
}

// 内层文件夹（第二层：内含笔记文件）
export interface Notebook {
  id: string
  name: string
  path: string
  children: Note[]
  isExpanded?: boolean
}

// 外层文件夹（第一层：Windows 下为 E:\notepad 下直接子目录；其它平台见后端）
export interface NoteGroup {
  id: string
  name: string
  path: string
  children: Notebook[]
  isExpanded?: boolean
}

/** 侧栏可选中项 */
export type SidebarSelectable = NoteGroup | Notebook | Note

// 编辑器状态
export interface EditorState {
  currentNote: Note | null
  content: string
  isDirty: boolean
}

// 应用状态
export interface AppState {
  noteGroups: NoteGroup[]
  selectedItem: SidebarSelectable | null
  editor: EditorState
  theme: 'light' | 'dark'
}
