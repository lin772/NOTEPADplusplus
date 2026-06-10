/** 纯文本文件 → TipTap 可加载的简单 HTML（每行一段） */
export function plainTextToTipTapHtml(text: string): string {
  const normalized = text.replace(/\r\n/g, '\n').replace(/\r/g, '\n')
  if (normalized.trim() === '') return '<p></p>'
  const lines = normalized.split('\n')
  return lines
    .map((line) => {
      const esc = line
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
      return esc.length === 0 ? '<p><br></p>' : `<p>${esc}</p>`
    })
    .join('')
}

/** TipTap HTML → 写入 .txt 的纯文本 */
export function tipTapHtmlToPlainText(html: string): string {
  if (typeof document === 'undefined') {
    return html.replace(/<[^>]*>/g, '')
  }
  const div = document.createElement('div')
  div.innerHTML = html
  return div.innerText.replace(/\u00a0/g, ' ')
}

export function isHtmlNotePath(path: string): boolean {
  const p = path.toLowerCase()
  return p.endsWith('.html') || p.endsWith('.htm')
}

/** 是否包含富文本/图片等（不能再用纯 .txt 无损保存）；仅多段 &lt;p&gt;纯文字&lt;/p&gt; 视为无格式 */
export function hasRichFormatting(html: string): boolean {
  const s = html.trim()
  if (!s) return false
  if (/<img\b/i.test(s)) return true
  if (/data-file-attachment\s*=\s*["']1["']/i.test(s)) return true
  if (/style\s*=/i.test(s)) return true
  if (/<p\s[^>]*>/i.test(s)) return true
  const stripped = s
    .replace(/<\/?p>/gi, '')
    .replace(/<br\s[^>]*>/gi, '')
    .replace(/<br\s*\/?>/gi, '')
    .trim()
  if (!stripped) return false
  return /<[a-z!?]/i.test(stripped)
}

/** 用于比较「是否等价于纯段落 HTML」，忽略空白与大小写 */
export function normalizeHtmlPayload(s: string): string {
  return s.replace(/\s+/g, ' ').trim().replace(/>\s+</g, '><').toLowerCase()
}

/**
 * .txt 是否必须迁成 .html：有显式富文本，或与「先转纯文本再转回段落 HTML」不一致（说明有格式/结构）
 */
export function needsTxtToHtmlMigration(html: string): boolean {
  if (hasRichFormatting(html)) return true
  const plain = tipTapHtmlToPlainText(html)
  const rebuilt = plainTextToTipTapHtml(plain)
  return normalizeHtmlPayload(html) !== normalizeHtmlPayload(rebuilt)
}

/** 从完整路径取文件名（不含扩展名） */
export function stemFromPath(path: string): string {
  const base = path.replace(/\\/g, '/').split('/').pop() || ''
  const dot = base.lastIndexOf('.')
  return dot === -1 ? base : base.slice(0, dot)
}
