import { Node } from '@tiptap/core'

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    fileAttachment: {
      insertFileAttachment: (attrs: { relativePath: string; displayName: string }) => ReturnType
    }
  }
}

export const FileAttachment = Node.create({
  name: 'fileAttachment',
  group: 'block',
  atom: true,
  draggable: true,

  addAttributes() {
    return {
      relativePath: { default: null },
      displayName: { default: null }
    }
  },

  parseHTML() {
    return [
      {
        tag: 'div[data-file-attachment="1"]',
        getAttrs: (el) => {
          if (!(el instanceof HTMLElement)) return false
          const rel = el.getAttribute('data-relative-path')
          if (!rel) return false
          return {
            relativePath: rel,
            displayName: el.getAttribute('data-display-name') || '附件'
          }
        }
      }
    ]
  },

  renderHTML({ node }) {
    const rel = (node.attrs.relativePath as string) || ''
    const label = (node.attrs.displayName as string) || '附件'
    return [
      'div',
      {
        'data-file-attachment': '1',
        class: 'file-attachment-node',
        'data-relative-path': rel,
        'data-display-name': label
      },
      ['span', { class: 'file-attachment-icon', 'aria-hidden': 'true' }, '📎'],
      ['span', { class: 'file-attachment-label' }, label],
      [
        'button',
        {
          type: 'button',
          class: 'file-attachment-open',
          contenteditable: 'false',
          title: '用系统默认程序打开'
        },
        '打开'
      ],
      [
        'button',
        {
          type: 'button',
          class: 'file-attachment-remove',
          contenteditable: 'false',
          title: '从笔记中移除并删除磁盘上的文件'
        },
        '删除'
      ]
    ]
  },

  addCommands() {
    return {
      insertFileAttachment:
        (attrs: { relativePath: string; displayName: string }) =>
        ({ commands }) =>
          commands.insertContent({ type: this.name, attrs })
    }
  }
})
