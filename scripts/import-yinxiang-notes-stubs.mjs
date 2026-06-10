/**
 * 解析印象笔记 / Evernote 导出的 .notes / .enex（部分为加密正文时）
 * - 提取：<title>、未加密的 <resource> 图片（base64）
 * - 正文若为 base64:aes 则无法解密，生成占位 HTML 说明如何重新导出
 *
 * 用法：node scripts/import-yinxiang-notes-stubs.mjs "C:\path\to\文件.notes" [输出目录]
 */
import fs from 'node:fs'
import path from 'node:path'

const src = process.argv[2]
const outDirArg = process.argv[3]

if (!src || !fs.existsSync(src)) {
  console.error('用法: node scripts/import-yinxiang-notes-stubs.mjs <源.notes/.enex> [输出目录]')
  process.exit(1)
}

const baseName = path.basename(src, path.extname(src))
const outRoot = outDirArg || path.join(process.cwd(), 'import-stubs', baseName)

function safeFileStem(title) {
  return (
    title
      .replace(/[<>:"/\\|?*]/g, '_')
      .replace(/\s+/g, ' ')
      .trim()
      .slice(0, 80) || 'untitled'
  )
}

const xml = fs.readFileSync(src, 'utf8')
const blocks = xml.split('<note>').slice(1)

const manifest = { source: src, notes: [], warning: null }

if (!blocks.length) {
  console.error('未找到 <note> 节点')
  process.exit(1)
}

let hasEncrypted = false
for (const block of blocks) {
  const tm = block.match(/<title>([^<]*)<\/title>/)
  const title = tm ? tm[1].trim() : 'untitled'
  const encrypted = /encoding="base64:aes"/.test(block)
  if (encrypted) hasEncrypted = true

  const stem = safeFileStem(title)
  const noteDir = path.join(outRoot, stem)
  fs.mkdirSync(noteDir, { recursive: true })

  const images = []
  const re = /<resource>[\s\S]*?<data encoding="base64">\s*([\s\S]*?)\s*<\/data>[\s\S]*?<mime>([^<]+)<\/mime>/g
  let m
  let idx = 0
  while ((m = re.exec(block)) !== null) {
    const b64 = m[1].replace(/\s+/g, '')
    const mime = m[2].trim()
    const ext = mime.includes('png') ? 'png' : mime.includes('jpeg') || mime.includes('jpg') ? 'jpg' : 'bin'
    const fn = `image_${idx++}.${ext}`
    try {
      fs.writeFileSync(path.join(noteDir, fn), Buffer.from(b64, 'base64'))
      images.push(fn)
    } catch {
      images.push(`(写入失败 ${fn})`)
    }
  }

  const imgHtml =
    images.length === 0
      ? ''
      : `<p>从导出文件中提取的图片：</p>${images.map((f) => `<p><img src="${f}" alt="" /></p>`).join('\n')}`

  const body = encrypted
    ? `<p><strong>此条正文在导出时为 AES 加密（encoding="base64:aes"），本工具无法解密。</strong></p>
<p>请在 <strong>印象笔记 / Evernote</strong> 中重新导出为 <strong>不加密</strong> 的 .enex，或使用「另存为 HTML」后再粘贴到本应用。</p>
<p>原标题：<code>${escapeHtml(title)}</code></p>
${imgHtml}`
    : `<p>（未检测到加密标记，但解析逻辑可能不完整，请核对。）</p><p>原标题：${escapeHtml(title)}</p>${imgHtml}`

  const html = `<!DOCTYPE html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title></head><body>${body}</body></html>`
  fs.writeFileSync(path.join(noteDir, `${stem}.html`), html, 'utf8')

  manifest.notes.push({ title, encrypted, images: images.length, folder: noteDir })
}

function escapeHtml(s) {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

if (hasEncrypted) {
  manifest.warning =
    '源文件中笔记正文为 AES 加密，已生成占位页。请从印象笔记客户端「不加密」重新导出后再用专业 ENEX 工具转换。'
}

fs.writeFileSync(path.join(outRoot, 'manifest.json'), JSON.stringify(manifest, null, 2), 'utf8')
fs.writeFileSync(
  path.join(outRoot, 'README_导入说明.txt'),
  [
    '本目录由 scripts/import-yinxiang-notes-stubs.mjs 自动生成。',
    '',
    '若 manifest.json 中 encrypted 为 true：',
    '  正文无法从 .notes 解密，只能提取部分内嵌图片（若有）。',
    '  请到印象笔记 Windows 客户端：',
    '    - 尝试导出笔记本时取消「加密」选项；或',
    '    - 将笔记导出为单个 HTML / 复制正文到本应用新建 .html 笔记。',
    '',
    '导入本应用：',
    '  将本文件夹整体复制到「文档\\MyLocalNotes\\你的笔记本文件夹」下，',
    '  或在本应用中新建笔记本后，把各子文件夹中的 .html 移入该笔记本目录。',
    '',
    '注意：当前应用每条笔记对应一个 .html 文件；本脚本为每条笔记建了一个子文件夹（含提取的图片）。',
    '若需单文件笔记，请手动把图片与 .html 合并到应用附件目录规则下，或只用占位页再手动粘贴正文。',
    ''
  ].join('\r\n'),
  'utf8'
)

console.log('输出目录:', outRoot)
console.log('笔记数:', manifest.notes.length)
if (manifest.warning) console.warn(manifest.warning)
