import type { NoteGroup, Notebook, Note, SidebarSelectable } from '../types'

export function isNoteGroupItem(sel: SidebarSelectable | null, groups: NoteGroup[]): sel is NoteGroup {
  if (!sel || !('children' in sel)) return false
  return groups.some((g) => g.path === (sel as NoteGroup).path)
}

export function isNotebookItem(sel: SidebarSelectable | null, groups: NoteGroup[]): sel is Notebook {
  if (!sel || !('children' in sel)) return false
  if (groups.some((g) => g.path === (sel as NoteGroup).path)) return false
  return groups.some((g) => g.children?.some((nb) => nb.path === (sel as Notebook).path))
}

export function isNoteItem(sel: SidebarSelectable | null): sel is Note {
  return sel != null && 'modifiedAt' in sel && !('children' in sel)
}
