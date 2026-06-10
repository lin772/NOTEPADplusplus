export type EditorFontOption = { id: string; label: string; stack: string }

/** 富文本工具栏：按选区设置 font-family（全局默认见 assets/style.css 中 --app-font-family） */
export const EDITOR_FONT_OPTIONS: EditorFontOption[] = [
  {
    id: 'mono',
    label: '等宽',
    stack:
      "'SF Mono', Monaco, 'Cascadia Code', 'Roboto Mono', Consolas, 'Courier New', monospace"
  },
  {
    id: 'yahei',
    label: '微软雅黑',
    stack: "'Microsoft YaHei', '微软雅黑', ui-sans-serif, system-ui, sans-serif"
  },
  { id: 'simsun', label: '宋体', stack: "'SimSun', '宋体', serif" },
  { id: 'simhei', label: '黑体', stack: "'SimHei', '黑体', sans-serif" },
  { id: 'kaiti', label: '楷体', stack: "'KaiTi', '楷体', serif" },
  { id: 'fangsong', label: '仿宋', stack: "'FangSong', '仿宋', serif" },
  { id: 'lisu', label: '隶书', stack: "'LiSu', '隶书', serif" },
  {
    id: 'youyuan',
    label: '幼圆',
    stack: "'YouYuan', '幼圆', 'Microsoft YaHei', sans-serif"
  },
  {
    id: 'pingfang',
    label: '苹方 / PingFang',
    stack: "'PingFang SC', 'PingFang TC', 'Hiragino Sans GB', 'Microsoft YaHei', sans-serif"
  },
  {
    id: 'system-ui',
    label: '系统 UI',
    stack: "system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif"
  },
  {
    id: 'segoe',
    label: 'Segoe UI',
    stack: "'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif"
  },
  { id: 'arial', label: 'Arial', stack: "Arial, Helvetica, sans-serif" },
  {
    id: 'times',
    label: 'Times New Roman',
    stack: "'Times New Roman', Times, 'SimSun', serif"
  },
  { id: 'georgia', label: 'Georgia', stack: "Georgia, 'Times New Roman', serif" },
  { id: 'verdana', label: 'Verdana', stack: "Verdana, Geneva, sans-serif" },
  { id: 'tahoma', label: 'Tahoma', stack: "Tahoma, Geneva, sans-serif" },
  {
    id: 'consolas',
    label: 'Consolas',
    stack: "Consolas, 'Courier New', monospace"
  }
]

export function editorFontStackById(id: string): string {
  const o = EDITOR_FONT_OPTIONS.find((x) => x.id === id)
  return o?.stack ?? EDITOR_FONT_OPTIONS[0].stack
}
