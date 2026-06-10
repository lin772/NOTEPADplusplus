// ========================================
// 编辑器工具函数（仅保留当前 UI 实际使用的导出）
// ========================================

export interface SearchMatch {
  index: number
  length: number
  line: number
  column: number
}

function escapeRegExp(string: string): string {
  return string.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

/** 搜索纯文本中的关键词，返回匹配位置（用于侧栏/工具栏查找） */
export function searchText(content: string, query: string, caseSensitive = false): SearchMatch[] {
  if (!query) return []

  const matches: SearchMatch[] = []
  const lines = content.split('\n')
  const searchRegex = new RegExp(escapeRegExp(query), caseSensitive ? 'g' : 'gi')

  let globalIndex = 0

  for (let lineIndex = 0; lineIndex < lines.length; lineIndex++) {
    const line = lines[lineIndex]
    let match: RegExpExecArray | null
    searchRegex.lastIndex = 0
    while ((match = searchRegex.exec(line)) !== null) {
      matches.push({
        index: globalIndex + match.index,
        length: match[0].length,
        line: lineIndex + 1,
        column: match.index + 1
      })
    }

    globalIndex += line.length + 1
  }

  return matches
}

export function formatJSON(text: string): string {
  try {
    const parsed = JSON.parse(text)
    return JSON.stringify(parsed, null, 2)
  } catch {
    throw new Error('无效的 JSON 格式')
  }
}

export function minifyJSON(text: string): string {
  try {
    const parsed = JSON.parse(text)
    return JSON.stringify(parsed)
  } catch {
    throw new Error('无效的 JSON 格式')
  }
}

export function formatIndentation(text: string, useSpaces = true, indentSize = 2): string {
  const lines = text.split('\n')
  const indentChar = useSpaces ? ' '.repeat(indentSize) : '\t'

  let indentLevel = 0
  const result: string[] = []

  for (const line of lines) {
    const trimmed = line.trim()

    if (trimmed.startsWith('}') || trimmed.startsWith(']') || trimmed.startsWith('</') || trimmed.startsWith('end')) {
      indentLevel = Math.max(0, indentLevel - 1)
    }

    if (trimmed) {
      result.push(indentChar.repeat(indentLevel) + trimmed)
    } else {
      result.push('')
    }

    if (
      trimmed.endsWith('{') ||
      trimmed.endsWith('[') ||
      (trimmed.endsWith('>') && !trimmed.startsWith('</')) ||
      trimmed.match(/:\s*$/)
    ) {
      indentLevel++
    }
  }

  return result.join('\n')
}

export function getLineCount(text: string): number {
  return text.split('\n').length
}

export function detectFileType(filename: string): 'json' | 'text' | 'code' | 'html' {
  const ext = filename.split('.').pop()?.toLowerCase()

  if (ext === 'htm' || ext === 'html') return 'html'
  if (ext === 'json') return 'json'
  if (['js', 'ts', 'vue', 'html', 'css', 'py', 'rs', 'java', 'cpp', 'c'].includes(ext || '')) {
    return 'code'
  }
  return 'text'
}
