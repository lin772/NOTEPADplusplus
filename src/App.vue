<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import Sidebar from './components/Sidebar.vue'
import Editor from './components/Editor.vue'
import NotebookCardsPanel from './components/NotebookCardsPanel.vue'
import { openExternalFile, setTheme, state } from './store'
import { isNotebookItem, isNoteItem, isNoteGroupItem } from './utils/sidebarSelection'

const SIDEBAR_WIDTH_KEY = 'notepad-plus-plus-sidebar-width'
/**
 * 侧栏可拖到的最窄宽度（默认 280px）。再窄时由侧栏自身 min-width + 本容器 overflow-x:auto
 * 出现横向滚动条，避免控件/标题被裁切。
 */
const SIDEBAR_MIN = 240
const SIDEBAR_MAX = 640

const sidebarWidthPx = ref(280)

function readSidebarWidth(): number {
  if (typeof localStorage === 'undefined') return 280
  try {
    const n = parseInt(localStorage.getItem(SIDEBAR_WIDTH_KEY) || '', 10)
    if (Number.isFinite(n)) return Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, n))
  } catch {
    /* ignore */
  }
  return 280
}

function persistSidebarWidth() {
  if (typeof localStorage === 'undefined') return
  try {
    localStorage.setItem(SIDEBAR_WIDTH_KEY, String(sidebarWidthPx.value))
  } catch {
    /* ignore */
  }
}

let splitDragging = false

function onSplitMouseMove(e: MouseEvent) {
  if (!splitDragging) return
  const next = Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, e.clientX))
  sidebarWidthPx.value = next
}

function onSplitMouseUp() {
  if (!splitDragging) return
  splitDragging = false
  document.body.style.cursor = ''
  document.body.style.userSelect = ''
  document.removeEventListener('mousemove', onSplitMouseMove, true)
  document.removeEventListener('mouseup', onSplitMouseUp, true)
  persistSidebarWidth()
}

function startSplitResize(e: MouseEvent) {
  e.preventDefault()
  splitDragging = true
  document.body.style.cursor = 'col-resize'
  document.body.style.userSelect = 'none'
  document.addEventListener('mousemove', onSplitMouseMove, true)
  document.addEventListener('mouseup', onSplitMouseUp, true)
}

onMounted(() => {
  sidebarWidthPx.value = readSidebarWidth()
  setTheme(state.theme)
})

onUnmounted(() => {
  window.removeEventListener('mousemove', onSplitMouseMove)
  window.removeEventListener('mouseup', onSplitMouseUp)
})

async function handleOpenExternalFile() {
  try {
    const selected = await open({
      multiple: false,
      filters: [{
        name: '文本文件',
        extensions: ['txt']
      }, {
        name: '所有文件',
        extensions: ['*']
      }]
    })
    
    if (selected && typeof selected === 'string') {
      await openExternalFile(selected)
    }
  } catch (error) {
    console.error('选择文件失败:', error)
    alert('打开文件失败: ' + error)
  }
}

function toggleTheme() {
  const newTheme = state.theme === 'light' ? 'dark' : 'light'
  setTheme(newTheme)
}

/** 选中任意文件夹（第一层/第二层）时，右侧都显示卡片网格；选中笔记时显示编辑器 */
const showNotebookCards = computed(
  () =>
    isNotebookItem(state.selectedItem, state.noteGroups) ||
    isNoteGroupItem(state.selectedItem, state.noteGroups)
)
const showEditor = computed(() => isNoteItem(state.selectedItem))
const showRightPlaceholder = computed(() => {
  if (showNotebookCards.value || showEditor.value) return false
  return state.selectedItem === null
})

const rightPlaceholderLines = computed(() => {
  return {
    title: '请选择文件夹',
    hint: '点击左侧文件夹，在右侧以卡片查看该文件夹下的笔记。'
  }
})

</script>

<template>
  <div id="app" class="app-container">
    <!-- 标题栏菜单 -->
    <div class="titlebar">
      <div class="titlebar-left">
        <span class="app-name">
          <span class="app-name-logo" aria-hidden="true">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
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
          <span>Notepad++</span>
        </span>
      </div>
      <div class="titlebar-menu">
        <button class="menu-btn" @click="handleOpenExternalFile">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path>
            <polyline points="14 2 14 8 20 8"></polyline>
          </svg>
          打开外部文件
        </button>
        <button class="menu-btn" @click="toggleTheme">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <circle cx="12" cy="12" r="5"></circle>
            <path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"></path>
          </svg>
          {{ state.theme === 'light' ? '深色模式' : '浅色模式' }}
        </button>
      </div>
    </div>
    
    <!-- 主内容区 -->
    <div class="main-content">
      <div class="sidebar-pane" :style="{ width: `${sidebarWidthPx}px` }">
        <Sidebar />
      </div>
      <div
        class="main-splitter"
        role="separator"
        aria-orientation="vertical"
        aria-label="拖动调整侧栏宽度"
        tabindex="0"
        @mousedown="startSplitResize"
      />
      <div class="editor-pane">
        <NotebookCardsPanel v-if="showNotebookCards" class="editor-pane-cards" />
        <div v-show="showEditor" class="editor-pane-editor">
          <Editor />
        </div>
        <div v-if="showRightPlaceholder" class="editor-pane-placeholder">
          <p class="editor-pane-placeholder-title">{{ rightPlaceholderLines.title }}</p>
          <p class="editor-pane-placeholder-hint">{{ rightPlaceholderLines.hint }}</p>
        </div>
      </div>
    </div>
  </div>
</template>

<style>
/* ========================================
   应用容器
   ======================================== */

.app-container {
  display: flex;
  flex-direction: column;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  background: var(--bg-primary);
}

/* ========================================
   标题栏 - 精致设计
   ======================================== */

.titlebar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: 40px;
  padding: 0 14px;
  background: var(--titlebar-bg);
  border-bottom: 1px solid var(--border-color);
  -webkit-app-region: drag;
  position: relative;
  z-index: 100;
}

.titlebar::after {
  content: '';
  position: absolute;
  bottom: 0;
  left: 0;
  right: 0;
  height: 1px;
  background: linear-gradient(90deg, transparent, var(--border-color), transparent);
}

.titlebar-left {
  display: flex;
  align-items: center;
}

.app-name {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  display: flex;
  align-items: center;
  gap: 8px;
  letter-spacing: -0.2px;
}

.app-name-logo {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
  opacity: 0.92;
}

.titlebar-menu {
  display: flex;
  align-items: center;
  gap: var(--spacing-xs);
  -webkit-app-region: no-drag;
}

.menu-btn {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
  transition: all var(--transition-fast);
  position: relative;
  overflow: hidden;
}

.menu-btn::before {
  content: '';
  position: absolute;
  inset: 0;
  background: var(--hover-bg);
  opacity: 0;
  transition: opacity var(--transition-fast);
  border-radius: var(--radius-md);
}

.menu-btn:hover {
  color: var(--text-primary);
  border-color: var(--border-color);
}

.menu-btn:hover::before {
  opacity: 1;
}

.menu-btn:active {
  transform: scale(0.98);
}

.menu-btn svg {
  position: relative;
  z-index: 1;
  transition: transform var(--transition-fast);
}

.menu-btn:hover svg {
  transform: scale(1.1);
}

/* ========================================
   主内容区
   ======================================== */

.main-content {
  flex: 1;
  display: flex;
  overflow: hidden;
  position: relative;
  min-height: 0;
}

.sidebar-pane {
  flex-shrink: 0;
  height: 100%;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  scrollbar-width: thin;
  border-right: 1px solid var(--border-color);
}

.sidebar-pane::-webkit-scrollbar {
  height: 6px;
}

.sidebar-pane::-webkit-scrollbar-thumb {
  background: var(--scrollbar-thumb);
  border-radius: 3px;
}

.sidebar-pane::-webkit-scrollbar-thumb:hover {
  background: var(--scrollbar-thumb-hover);
}

.main-splitter {
  flex-shrink: 0;
  width: 10px;
  margin: 0 -3px;
  cursor: col-resize;
  background: transparent;
  position: relative;
  z-index: 10;
  align-self: stretch;
  -webkit-app-region: no-drag;
  touch-action: none;
}

.main-splitter::after {
  content: '';
  position: absolute;
  left: 50%;
  top: 0;
  bottom: 0;
  width: 1px;
  transform: translateX(-50%);
  background: var(--border-color);
  transition: background 0.15s ease, box-shadow 0.15s ease;
}

.main-splitter:hover::after,
.main-splitter:focus-visible::after {
  background: var(--primary-color);
  box-shadow: 0 0 0 1px var(--primary-light);
}

.main-splitter:focus-visible {
  outline: none;
}

.editor-pane {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  position: relative;
}

.editor-pane-cards,
.editor-pane-editor {
  flex: 1;
  min-height: 0;
  min-width: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.editor-pane-placeholder {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 32px 24px;
  color: var(--text-secondary);
  background: var(--editor-bg);
  text-align: center;
}

.editor-pane-placeholder-title {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.editor-pane-placeholder-hint {
  margin: 0;
  font-size: 13px;
  line-height: 1.6;
  max-width: 360px;
}

/* ========================================
   响应式调整
   ======================================== */

@media (max-width: 768px) {
  .titlebar {
    padding: 0 12px;
    height: 40px;
  }
  
  .menu-btn {
    padding: 5px 10px;
    font-size: 12px;
  }
  
  .menu-btn span {
    display: none;
  }
  
  .main-content {
    flex-direction: column;
  }

  .sidebar-pane {
    width: 100% !important;
    height: auto;
    max-height: 42vh;
    flex-shrink: 0;
    overflow-x: hidden;
  }

  .main-splitter {
    display: none;
  }

  .editor-pane {
    flex: 1;
    min-height: 0;
  }
}

/* ========================================
   减少动画偏好
   ======================================== */

@media (prefers-reduced-motion: reduce) {
  .menu-btn,
  .menu-btn::before,
  .menu-btn svg {
    transition: none;
  }
}
</style>
