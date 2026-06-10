// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use tauri::Manager;

/// 笔记根目录下第一层文件夹（组）的显示顺序
const GROUP_ORDER_FILE: &str = ".np_group_order.json";
/// 第一层下子文件夹（笔记本目录）的显示顺序（磁盘上文件夹名列表）
const NOTEBOOK_ORDER_FILE: &str = ".np_notebook_order.json";
/// 单个子文件夹内笔记文件的显示顺序（含扩展名的文件名列表）
const NOTE_ORDER_FILE: &str = ".np_note_order.json";

/// 笔记本文件夹（第二层：内含笔记文件）
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Notebook {
    pub id: String,
    pub name: String,
    pub path: String,
    pub children: Vec<Note>,
    #[serde(default)]
    pub is_expanded: bool,
}

/// 第一层文件夹（根下直接子目录），其下为笔记本文件夹，再下为笔记文件
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NoteGroup {
    pub id: String,
    pub name: String,
    pub path: String,
    pub children: Vec<Notebook>,
    #[serde(default)]
    pub is_expanded: bool,
}

/// 笔记数据结构
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    pub modified_at: u64,
}

/// Windows：有 E: 盘时使用 `E:\notepad`；无 E: 盘时需在首次创建笔记本前由用户选择目录（见 `set_notes_storage_root`），路径存于应用配置目录下的 `notes_storage_root.txt`。
#[cfg(target_os = "windows")]
const NOTES_ROOT_WIN: &str = r"E:\notepad";

/// 前端与 `invoke` 错误匹配用：无 E 盘且尚未选择存储目录
const NOTES_ROOT_UNCONFIGURED: &str = "NOTES_ROOT_UNCONFIGURED";

fn notes_storage_config_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("无法获取应用配置目录: {}", e))?;
    Ok(dir.join("notes_storage_root.txt"))
}

/// 无 E: 时用户自选的笔记根目录（仅 Windows 读此文件）
fn read_stored_custom_notes_root(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        return Ok(None);
    }
    #[cfg(target_os = "windows")]
    {
        let cfg = notes_storage_config_file(app)?;
        if !cfg.is_file() {
            return Ok(None);
        }
        let s = fs::read_to_string(&cfg).map_err(|e| format!("读取笔记存储路径配置失败: {}", e))?;
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let pb = PathBuf::from(trimmed);
        if !pb.is_absolute() {
            return Ok(None);
        }
        Ok(Some(pb))
    }
}

/// 解析笔记根：有则 `Some`，无 E 且未配置则为 `None`（侧栏显示空树，待用户首次创建时选盘）
fn notes_storage_root_optional(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        let drive_e = Path::new(r"E:\");
        if drive_e.exists() {
            let notes_dir = PathBuf::from(NOTES_ROOT_WIN);
            if !notes_dir.exists() {
                fs::create_dir_all(&notes_dir).map_err(|e| format!("创建 E:\\notepad 失败: {}", e))?;
            }
            maybe_migrate_legacy_my_local_notes(app, &notes_dir)?;
            return Ok(Some(notes_dir));
        }
        match read_stored_custom_notes_root(app)? {
            Some(p) => {
                if p.exists() && !p.is_dir() {
                    return Err(format!(
                        "笔记存储路径不是文件夹（请检查配置或删除后重选）: {}",
                        p.display()
                    ));
                }
                if !p.exists() {
                    fs::create_dir_all(&p).map_err(|e| format!("创建笔记目录失败: {}", e))?;
                }
                return Ok(Some(p));
            }
            None => Ok(None),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let doc_dir = app
            .path()
            .document_dir()
            .map_err(|e| format!("无法获取文档目录: {}", e))?;
        let notes_dir = doc_dir.join("MyLocalNotes");
        if !notes_dir.exists() {
            fs::create_dir_all(&notes_dir).map_err(|e| format!("创建目录失败: {}", e))?;
        }
        Ok(Some(notes_dir))
    }
}

/// 获取笔记存储根目录（写操作必须成功；无 E 且未配置时返回固定错误串供前端弹窗选目录）
fn get_notes_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    notes_storage_root_optional(app)?.ok_or_else(|| NOTES_ROOT_UNCONFIGURED.to_string())
}

/// 无 E: 盘时由用户选择笔记根目录并持久化（仅 Windows 下在「未配置」时使用；存在 E: 盘时不必调用）
#[tauri::command]
fn set_notes_storage_root(app: tauri::AppHandle, path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if Path::new(r"E:\").exists() {
            return Err("当前已检测到 E: 盘，笔记固定使用 E:\\notepad，无需手动指定存储位置。".to_string());
        }
    }
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("路径为空".to_string());
    }
    let pb = PathBuf::from(trimmed);
    if !pb.is_absolute() {
        return Err("请选择绝对路径（例如 D:\\我的笔记）".to_string());
    }
    fs::create_dir_all(&pb).map_err(|e| format!("无法创建或使用该文件夹: {}", e))?;
    let to_store = pb
        .canonicalize()
        .unwrap_or_else(|_| pb.clone())
        .to_string_lossy()
        .to_string();
    let cfg = notes_storage_config_file(&app)?;
    if let Some(parent) = cfg.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {}", e))?;
    }
    fs::write(&cfg, to_store).map_err(|e| format!("保存笔记存储路径失败: {}", e))?;
    Ok(())
}

/// 生成唯一 ID（**不含下划线**），用于笔记条目等内存/前端 key，**不**再用于磁盘上的组/笔记本文件夹名。
fn generate_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let random = rand::random::<u16>();
    format!("{}{:04x}", timestamp, random)
}

/// 获取文件修改时间
fn get_modified_time(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 移除文件扩展名
fn remove_extension(filename: &str) -> String {
    Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .to_string()
}

/// `笔记名.html` → 同目录下 `笔记名.attachments`
fn attachment_dir_for_note_path(note_path: &Path) -> Option<PathBuf> {
    let parent = note_path.parent()?;
    let stem = note_path.file_stem()?.to_str()?;
    Some(parent.join(format!("{}.attachments", stem)))
}

fn sanitize_attachment_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect()
}

fn normalize_attachment_relative_path(path: &str) -> Result<String, String> {
    let s = path.trim();
    if s.is_empty() {
        return Err("附件路径为空".to_string());
    }
    if s.contains("..") {
        return Err("非法附件路径".to_string());
    }
    if s.starts_with('/') || s.starts_with('\\') {
        return Err("非法附件路径".to_string());
    }
    Ok(s.replace('\\', "/"))
}

fn sanitize_tree_folder_name(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("名称不能为空".to_string());
    }
    const ILLEGAL: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if s.chars().any(|c| ILLEGAL.contains(&c)) {
        return Err("名称不能包含下列字符: \\ / : * ? \" < > |".to_string());
    }
    if s == "." || s == ".." {
        return Err("不能使用该名称".to_string());
    }
    Ok(s.to_string())
}

fn dir_name_ignored(name: &str) -> bool {
    name.starts_with('.')
}

fn is_note_file_path(p: &Path) -> bool {
    p.is_file()
        && p.extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                let e = e.to_ascii_lowercase();
                e == "txt" || e == "html" || e == "htm"
            })
            .unwrap_or(false)
}

fn has_direct_note_files(dir: &Path) -> bool {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if is_note_file_path(&e.path()) {
                return true;
            }
        }
    }
    false
}

/// 旧版目录名 `{毫秒时间戳}{4位hex}_{显示名}` 中的 opaque id 前缀（与 `generate_id()` 格式一致）。
fn looks_like_legacy_opaque_id(head: &str) -> bool {
    if head.len() < 17 {
        return false;
    }
    let (digits, tail4) = head.split_at(head.len() - 4);
    if digits.len() < 13 {
        return false;
    }
    digits.chars().all(|c| c.is_ascii_digit())
        && tail4.chars().all(|c| c.is_ascii_hexdigit())
}

/// 从磁盘上的组/笔记本**文件夹 basename** 得到界面展示名。
/// - 新版：文件夹名即展示名（可含空格等，不含不透明 id）。
/// - 兼容旧版：`{opaqueId}_{显示名}`、`{毫秒}_{4hex}_{显示名}`。
fn display_name_from_tree_folder_basename(folder_name: &str) -> String {
    if let Some(first_us) = folder_name.find('_') {
        let head = &folder_name[..first_us];
        let tail = &folder_name[first_us + 1..];
        if let Some(second) = tail.find('_') {
            let maybe_rand_hex = &tail[..second];
            let rest = &tail[second + 1..];
            if head.chars().all(|c| c.is_ascii_digit())
                && maybe_rand_hex.len() == 4
                && maybe_rand_hex
                    .chars()
                    .all(|c| c.is_ascii_hexdigit())
            {
                return rest.to_string();
            }
        }
        if looks_like_legacy_opaque_id(head) {
            return tail.to_string();
        }
    }
    folder_name.to_string()
}

fn path_as_entity_id(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn existing_child_folder_basenames(parent: &Path) -> Result<HashSet<String>, String> {
    let rd = fs::read_dir(parent).map_err(|e| format!("读取目录失败: {}", e))?;
    let mut set = HashSet::new();
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if dir_name_ignored(n) {
            continue;
        }
        set.insert(n.to_string());
    }
    Ok(set)
}

/// 在 `parent` 下分配不与现有文件夹冲突的目录名：`base`、`base (2)`、…  
/// `ignore_basename`：重命名/移动时当前目录 basename，从冲突检测中排除。
fn allocate_unique_folder_basename(
    parent: &Path,
    base: &str,
    ignore_basename: Option<&str>,
) -> Result<String, String> {
    let mut used = existing_child_folder_basenames(parent)?;
    if let Some(ign) = ignore_basename {
        used.remove(ign);
    }
    if !used.contains(base) {
        return Ok(base.to_string());
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{} ({})", base, n);
        if !used.contains(&candidate) {
            return Ok(candidate);
        }
        n += 1;
    }
}

fn load_notes_in_notebook_dir(nb_path: &Path) -> Result<Vec<Note>, String> {
    let mut children = Vec::new();
    if let Ok(note_entries) = fs::read_dir(nb_path) {
        for note_entry in note_entries.flatten() {
            let note_path = note_entry.path();
            if is_note_file_path(&note_path) {
                let note_name = note_path
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Untitled");
                children.push(Note {
                    id: generate_id(),
                    name: note_name.to_string(),
                    path: note_path.to_string_lossy().to_string(),
                    content: None,
                    modified_at: get_modified_time(&note_path),
                });
            }
        }
    }
    sort_notes_by_order_file(nb_path, &mut children)?;
    Ok(children)
}

fn sort_notes_by_order_file(nb_path: &Path, children: &mut Vec<Note>) -> Result<(), String> {
    let order_path = note_order_path(nb_path);
    if !order_path.exists() {
        // 无顺序文件时按文件名稳定排序（若按修改时间，保存会改 mtime 导致顺序跳动）
        children.sort_by(|a, b| {
            let ka = Path::new(&a.path)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            let kb = Path::new(&b.path)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            ka.cmp(&kb)
        });
        return Ok(());
    }
    let disk_names: Vec<String> = children
        .iter()
        .filter_map(|n| Path::new(&n.path).file_name().map(|f| f.to_string_lossy().into_owned()))
        .collect();
    let saved = read_string_order_file(&order_path);
    let merged = merge_order_names(&disk_names, saved.as_deref());
    let rank: HashMap<String, usize> = merged
        .iter()
        .enumerate()
        .map(|(i, s)| (s.clone(), i))
        .collect();
    children.sort_by_key(|n| {
        let k = Path::new(&n.path)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        *rank.get(&k).unwrap_or(&usize::MAX)
    });
    Ok(())
}

fn load_notebook_from_path(path: &Path) -> Result<Notebook, String> {
    let folder_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let name = display_name_from_tree_folder_basename(folder_name);
    let id = path_as_entity_id(path);
    let children = load_notes_in_notebook_dir(path)?;
    Ok(Notebook {
        id,
        name,
        path: path.to_string_lossy().to_string(),
        children,
        is_expanded: true,
    })
}

fn sort_notebooks_by_order_file(group_path: &Path, notebooks: &mut Vec<Notebook>) -> Result<(), String> {
    let order_path = notebook_order_path(group_path);
    if !order_path.exists() {
        notebooks.sort_by(|a, b| a.name.cmp(&b.name));
        return Ok(());
    }
    let disk_names: Vec<String> = notebooks
        .iter()
        .filter_map(|nb| Path::new(&nb.path).file_name().map(|f| f.to_string_lossy().into_owned()))
        .collect();
    let saved = read_string_order_file(&order_path);
    let merged = merge_order_names(&disk_names, saved.as_deref());
    let rank: HashMap<String, usize> = merged
        .iter()
        .enumerate()
        .map(|(i, s)| (s.clone(), i))
        .collect();
    notebooks.sort_by_key(|nb| {
        let k = Path::new(&nb.path)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        *rank.get(&k).unwrap_or(&usize::MAX)
    });
    Ok(())
}

fn dir_has_no_visible_entries(path: &Path) -> bool {
    let Ok(rd) = fs::read_dir(path) else {
        return false;
    };
    for e in rd.flatten() {
        let n = e.file_name();
        let n = n.to_str().unwrap_or("");
        if !dir_name_ignored(n) {
            return false;
        }
    }
    true
}

fn list_immediate_child_dirs(path: &Path) -> Result<Vec<PathBuf>, String> {
    let rd = fs::read_dir(path).map_err(|e| format!("读取目录失败: {}", e))?;
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if dir_name_ignored(n) {
            continue;
        }
        out.push(p);
    }
    Ok(out)
}

fn read_string_order_file(path: &Path) -> Option<Vec<String>> {
    let s = fs::read_to_string(path).ok()?;
    serde_json::from_str(&s).ok()
}

fn write_string_order_file(path: &Path, names: &[String]) -> Result<(), String> {
    let s = serde_json::to_string_pretty(names).map_err(|e| format!("序列化排序失败: {}", e))?;
    fs::write(path, s).map_err(|e| format!("写入排序文件失败: {}", e))
}

/// 将磁盘上的名字与已保存顺序合并；无保存文件时 `saved` 为 None，结果按名字排序。
fn merge_order_names(disk: &[String], saved: Option<&[String]>) -> Vec<String> {
    let disk_set: HashSet<String> = disk.iter().cloned().collect();
    match saved {
        None => {
            let mut v = disk.to_vec();
            v.sort();
            v
        }
        Some(s) => {
            let mut out: Vec<String> = Vec::new();
            let mut used = HashSet::new();
            for name in s {
                if disk_set.contains(name) && !used.contains(name) {
                    out.push(name.clone());
                    used.insert(name.clone());
                }
            }
            let mut rest: Vec<String> = disk
                .iter()
                .filter(|n| !used.contains(*n))
                .cloned()
                .collect();
            rest.sort();
            out.extend(rest);
            out
        }
    }
}

/// 在「当前磁盘子项 basenames」与 `.np_*_order.json` 合并成展示序后，将其中一条 `old_entry` 替换为 `new_entry`，其它条目的相对顺序不变（用于重命名后避免被 `merge_order_names` 排到末尾）。
fn order_names_after_entry_renamed(
    disk_basenames: &[String],
    order_path: &Path,
    old_entry: &str,
    new_entry: &str,
) -> Result<Vec<String>, String> {
    let saved = read_string_order_file(order_path);
    let mut merged = merge_order_names(disk_basenames, saved.as_deref());
    if old_entry == new_entry {
        return Ok(merged);
    }
    let pos = merged
        .iter()
        .position(|e| e == old_entry)
        .ok_or_else(|| format!("内部错误: 排序列表中找不到 {}", old_entry))?;
    merged[pos] = new_entry.to_string();
    Ok(merged)
}

fn collect_note_filenames_in_dir(nb_dir: &Path) -> Result<Vec<String>, String> {
    let rd = fs::read_dir(nb_dir).map_err(|e| format!("读取笔记本目录失败: {}", e))?;
    let mut v = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if is_note_file_path(&p) {
            if let Some(n) = p.file_name().and_then(|x| x.to_str()) {
                v.push(n.to_string());
            }
        }
    }
    Ok(v)
}

fn reorder_names_in_list(
    list: &[String],
    moved: &str,
    anchor: &str,
    before_anchor: bool,
) -> Result<Vec<String>, String> {
    if moved == anchor {
        return Err("不能相对于自身排序".to_string());
    }
    let mut out: Vec<String> = list.to_vec();
    let im = out
        .iter()
        .position(|x| x == moved)
        .ok_or_else(|| "找不到被拖动的条目".to_string())?;
    out.remove(im);
    let ia = out
        .iter()
        .position(|x| x == anchor)
        .ok_or_else(|| "找不到锚点条目".to_string())?;
    let insert_idx = if before_anchor { ia } else { ia + 1 };
    let insert_idx = insert_idx.min(out.len());
    out.insert(insert_idx, moved.to_string());
    Ok(out)
}

fn group_order_path(root: &Path) -> PathBuf {
    root.join(GROUP_ORDER_FILE)
}

fn notebook_order_path(group_path: &Path) -> PathBuf {
    group_path.join(NOTEBOOK_ORDER_FILE)
}

fn note_order_path(nb_path: &Path) -> PathBuf {
    nb_path.join(NOTE_ORDER_FILE)
}

fn list_notebook_folder_basenames(group_path: &Path) -> Result<Vec<String>, String> {
    let subs = list_immediate_child_dirs(group_path)?;
    Ok(subs
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect())
}

/// 与 load_sidebar_tree 相同的「第一层组」目录名（用于排序文件）
fn list_group_folder_basenames_under_root(root: &Path) -> Result<Vec<String>, String> {
    let rd = fs::read_dir(root).map_err(|e| format!("读取根目录失败: {}", e))?;
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("");
        if dir_name_ignored(n) {
            continue;
        }
        if has_direct_note_files(&p) {
            continue;
        }
        out.push(n.to_string());
    }
    Ok(out)
}

fn sort_groups_by_order_file(root: &Path, groups: &mut Vec<NoteGroup>) -> Result<(), String> {
    let order_path = group_order_path(root);
    if !order_path.exists() {
        groups.sort_by(|a, b| a.name.cmp(&b.name));
        return Ok(());
    }
    let disk_names: Vec<String> = groups
        .iter()
        .filter_map(|g| Path::new(&g.path).file_name().map(|f| f.to_string_lossy().into_owned()))
        .collect();
    let saved = read_string_order_file(&order_path);
    let merged = merge_order_names(&disk_names, saved.as_deref());
    let rank: HashMap<String, usize> = merged
        .iter()
        .enumerate()
        .map(|(i, s)| (s.clone(), i))
        .collect();
    groups.sort_by_key(|g| {
        let k = Path::new(&g.path)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        *rank.get(&k).unwrap_or(&usize::MAX)
    });
    Ok(())
}

/// 旧版「分区」目录：自身不含笔记文件；多子文件夹、或单子文件夹内已有笔记、或仅包一层空笔记本。
fn should_flatten_legacy_stack_folder(stack_candidate: &Path) -> bool {
    if has_direct_note_files(stack_candidate) {
        return false;
    }
    let Ok(subs) = list_immediate_child_dirs(stack_candidate) else {
        return false;
    };
    if subs.is_empty() {
        return false;
    }
    if subs.len() >= 2 {
        return true;
    }
    let only = &subs[0];
    if has_direct_note_files(only) {
        return true;
    }
    dir_has_no_visible_entries(only)
}

fn unique_dest_under_parent(parent: &Path, preferred: &std::ffi::OsStr) -> PathBuf {
    let mut dest = parent.join(preferred);
    let base = preferred.to_string_lossy().to_string();
    let mut n = 0u32;
    while dest.exists() {
        n += 1;
        dest = parent.join(format!("{}_migrated{}", base, n));
    }
    dest
}

fn flatten_legacy_stack_into_group(stack_path: &Path, group_path: &Path) -> Result<(), String> {
    let subs = list_immediate_child_dirs(stack_path)?;
    for child in subs {
        let fname = child
            .file_name()
            .ok_or_else(|| format!("无效子路径: {:?}", child))?;
        let dest = unique_dest_under_parent(group_path, fname);
        fs::rename(&child, &dest).map_err(|e| {
            format!(
                "迁移分区子项失败 {:?} -> {:?}: {}",
                child, dest, e
            )
        })?;
    }
    fs::remove_dir(stack_path)
        .map_err(|e| format!("删除空分区目录失败 {:?}: {}", stack_path, e))?;
    Ok(())
}

/// 将旧四层结构中的「分区」层拍平：组/分区/笔记本 → 组/笔记本
fn migrate_flatten_legacy_stacks_in_group(group_path: &Path) -> Result<(), String> {
    loop {
        let children = list_immediate_child_dirs(group_path)?;
        let mut flattened_any = false;
        for c in children {
            if should_flatten_legacy_stack_folder(&c) {
                flatten_legacy_stack_into_group(&c, group_path)?;
                flattened_any = true;
            }
        }
        if !flattened_any {
            break;
        }
    }
    Ok(())
}

fn load_group_from_path(path: &Path) -> Result<NoteGroup, String> {
    migrate_flatten_legacy_stacks_in_group(path)?;
    let folder_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let name = display_name_from_tree_folder_basename(folder_name);
    let id = path_as_entity_id(path);
    let mut notebooks = Vec::new();
    for p in list_immediate_child_dirs(path)? {
        notebooks.push(load_notebook_from_path(&p)?);
    }
    sort_notebooks_by_order_file(path, &mut notebooks)?;
    Ok(NoteGroup {
        id,
        name,
        path: path.to_string_lossy().to_string(),
        children: notebooks,
        is_expanded: true,
    })
}

/// 旧版：笔记根目录下直接为「含 .html 的笔记本文件夹」。迁移到 组/分区/笔记本 四层结构。
fn migrate_legacy_notebooks_to_default_stack(root: &Path) -> Result<(), String> {
    let mut legacy_dirs: Vec<PathBuf> = Vec::new();
    let rd = fs::read_dir(root).map_err(|e| format!("读取根目录失败: {}", e))?;
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if dir_name_ignored(name) {
            continue;
        }
        if name == "legacygroup_默认组" {
            continue;
        }
        if has_direct_note_files(&p) {
            legacy_dirs.push(p);
        }
    }
    if legacy_dirs.is_empty() {
        return Ok(());
    }
    let gpath = root.join("legacygroup_默认组");
    let spath = gpath.join("legacystack_默认分区");
    fs::create_dir_all(&spath).map_err(|e| format!("创建迁移目录失败: {}", e))?;
    for old in legacy_dirs {
        let fname = old
            .file_name()
            .ok_or_else(|| format!("无效路径: {:?}", old))?
            .to_str()
            .ok_or("无效文件夹名")?;
        let dest = spath.join(fname);
        if dest.exists() {
            return Err(format!("无法迁移 {:?}：目标已存在", old));
        }
        fs::rename(&old, &dest).map_err(|e| format!("迁移 {:?} 失败: {}", old, e))?;
    }
    Ok(())
}

// ========================================
// 命令：创建笔记本组（第一层：根下文件夹）
// ========================================
#[tauri::command]
fn create_notebook_group(app: tauri::AppHandle, name: String) -> Result<NoteGroup, String> {
    let root = get_notes_root(&app)?;
    let n = sanitize_tree_folder_name(&name)?;
    let folder_name = allocate_unique_folder_basename(&root, &n, None)?;
    let p = root.join(&folder_name);
    fs::create_dir(&p).map_err(|e| format!("创建笔记本组失败: {}", e))?;
    let disp = display_name_from_tree_folder_basename(&folder_name);
    Ok(NoteGroup {
        id: path_as_entity_id(&p),
        name: disp,
        path: p.to_string_lossy().to_string(),
        children: vec![],
        is_expanded: true,
    })
}

// ========================================
// 命令：在组下创建笔记本文件夹（第二层，内含笔记）
// ========================================
#[tauri::command]
fn create_notebook_in_group(_app: tauri::AppHandle, group_path: String, name: String) -> Result<Notebook, String> {
    let gp = Path::new(group_path.trim());
    if !gp.is_dir() {
        return Err("文件夹目录不存在或不是文件夹".to_string());
    }
    let n = sanitize_tree_folder_name(&name)?;
    let folder_name = allocate_unique_folder_basename(gp, &n, None)?;
    let p = gp.join(&folder_name);
    fs::create_dir(&p).map_err(|e| format!("创建笔记本文件夹失败: {}", e))?;
    let disp = display_name_from_tree_folder_basename(&folder_name);
    Ok(Notebook {
        id: path_as_entity_id(&p),
        name: disp,
        path: p.to_string_lossy().to_string(),
        children: vec![],
        is_expanded: true,
    })
}

/// `root` 与 `p` 均须为 canonical；返回 `p` 相对 `root` 的路径深度（仅 Normal 段）
fn path_depth_under_root(root: &Path, p: &Path) -> Result<usize, String> {
    if !p.starts_with(root) {
        return Err("路径不在笔记根目录内".to_string());
    }
    let rel = p.strip_prefix(root).map_err(|_| "路径前缀无效".to_string())?;
    Ok(
        rel
            .components()
            .filter(|c| matches!(c, std::path::Component::Normal(_)))
            .count(),
    )
}

/// 将子文件夹（笔记本目录）移动到另一第一层文件夹下，整目录移动（含其下所有笔记与附件）
#[tauri::command]
fn move_notebook_to_group(
    app: tauri::AppHandle,
    notebook_path: String,
    target_group_path: String,
) -> Result<String, String> {
    let root = get_notes_root(&app)?;
    let nb = Path::new(notebook_path.trim());
    let tgt = Path::new(target_group_path.trim());
    let root_c = root.canonicalize().map_err(|e| format!("根目录无效: {}", e))?;
    let nb_c = nb.canonicalize().map_err(|e| format!("源子文件夹无效: {}", e))?;
    let tgt_c = tgt.canonicalize().map_err(|e| format!("目标第一层文件夹无效: {}", e))?;
    if !nb_c.is_dir() || !tgt_c.is_dir() {
        return Err("源或目标不是有效文件夹".to_string());
    }
    let d_nb = path_depth_under_root(&root_c, &nb_c)?;
    let d_tgt = path_depth_under_root(&root_c, &tgt_c)?;
    if d_nb != 2 {
        return Err("只能移动「子文件夹」到另一第一层文件夹下（层级不匹配）".to_string());
    }
    if d_tgt != 1 {
        return Err("拖放目标必须是第一层文件夹（层级不匹配）".to_string());
    }
    if nb_c.parent().map(|p| p == tgt_c).unwrap_or(false) {
        return Ok(nb_c.to_string_lossy().to_string());
    }
    if tgt_c.starts_with(&nb_c) {
        return Err("不能移动到自身子路径下".to_string());
    }
    let fname = nb_c
        .file_name()
        .and_then(|f| f.to_str())
        .ok_or_else(|| "无效的源文件夹名".to_string())?;
    let base = display_name_from_tree_folder_basename(fname);
    let dest_bn = allocate_unique_folder_basename(&tgt_c, &base, None)?;
    let dest = tgt_c.join(&dest_bn);
    fs::rename(&nb_c, &dest).map_err(|e| format!("移动子文件夹失败: {}", e))?;
    Ok(dest.to_string_lossy().to_string())
}

/// 将笔记文件移动到另一子文件夹下（含同名 `.attachments` 目录若存在）
#[tauri::command]
fn move_note_to_notebook(
    app: tauri::AppHandle,
    note_path: String,
    target_notebook_path: String,
) -> Result<String, String> {
    let root = get_notes_root(&app)?;
    let src = Path::new(note_path.trim());
    let tgt_nb = Path::new(target_notebook_path.trim());
    let root_c = root.canonicalize().map_err(|e| format!("根目录无效: {}", e))?;
    let src_c = src.canonicalize().map_err(|e| format!("源笔记路径无效: {}", e))?;
    let tgt_c = tgt_nb.canonicalize().map_err(|e| format!("目标子文件夹无效: {}", e))?;
    if !src_c.is_file() {
        return Err("源不是有效文件".to_string());
    }
    if !tgt_c.is_dir() {
        return Err("目标不是文件夹".to_string());
    }
    let d_src = path_depth_under_root(&root_c, &src_c)?;
    let d_tgt = path_depth_under_root(&root_c, &tgt_c)?;
    if d_src != 3 {
        return Err("只能移动笔记文件到子文件夹中（层级不匹配）".to_string());
    }
    if d_tgt != 2 {
        return Err("拖放目标必须是盛放笔记的子文件夹（层级不匹配）".to_string());
    }
    if src_c.parent().map(|p| p == tgt_c).unwrap_or(false) {
        return Ok(src_c.to_string_lossy().to_string());
    }
    let fname = src_c
        .file_name()
        .ok_or_else(|| "无效文件名".to_string())?;
    let dest = unique_dest_under_parent(&tgt_c, fname);
    fs::rename(&src_c, &dest).map_err(|e| format!("移动笔记失败: {}", e))?;
    let old_attach = attachment_dir_for_note_path(&src_c);
    if let Some(oa) = old_attach {
        if oa.is_dir() {
            if let Some(na) = attachment_dir_for_note_path(&dest) {
                if !na.exists() {
                    let _ = fs::rename(&oa, &na);
                }
            }
        }
    }
    Ok(dest.to_string_lossy().to_string())
}

/// 调整同一第一层文件夹下两个子文件夹的显示顺序（写入 `.np_notebook_order.json`，不重命名磁盘目录）
#[tauri::command]
fn reorder_notebook(
    app: tauri::AppHandle,
    notebook_path: String,
    anchor_notebook_path: String,
    before_anchor: bool,
) -> Result<(), String> {
    let root = get_notes_root(&app)?;
    let root_c = root.canonicalize().map_err(|e| format!("根目录无效: {}", e))?;
    let nb = Path::new(notebook_path.trim());
    let anchor = Path::new(anchor_notebook_path.trim());
    let nb_c = nb.canonicalize().map_err(|e| format!("源子文件夹无效: {}", e))?;
    let anchor_c = anchor.canonicalize().map_err(|e| format!("锚点子文件夹无效: {}", e))?;
    if !nb_c.is_dir() || !anchor_c.is_dir() {
        return Err("源或锚点不是有效文件夹".to_string());
    }
    let parent_nb = nb_c.parent().ok_or_else(|| "无效父路径".to_string())?;
    let parent_anchor = anchor_c.parent().ok_or_else(|| "无效父路径".to_string())?;
    if parent_nb != parent_anchor {
        return Err("只能在同一第一层文件夹下调整子文件夹顺序".to_string());
    }
    let d_nb = path_depth_under_root(&root_c, &nb_c)?;
    let d_anchor = path_depth_under_root(&root_c, &anchor_c)?;
    if d_nb != 2 || d_anchor != 2 {
        return Err("层级不匹配".to_string());
    }
    if nb_c == anchor_c {
        return Ok(());
    }
    let parent = parent_nb;
    let disk = list_notebook_folder_basenames(parent)?;
    let order_path = notebook_order_path(parent);
    let saved = read_string_order_file(&order_path);
    let merged = merge_order_names(&disk, saved.as_deref());
    let moved = nb_c
        .file_name()
        .ok_or_else(|| "无效的源文件夹名".to_string())?
        .to_string_lossy();
    let anch = anchor_c
        .file_name()
        .ok_or_else(|| "无效的锚点文件夹名".to_string())?
        .to_string_lossy();
    let new_order = reorder_names_in_list(&merged, moved.as_ref(), anch.as_ref(), before_anchor)?;
    write_string_order_file(&order_path, &new_order)?;
    Ok(())
}

/// 调整同一子文件夹内两条笔记的显示顺序（写入 `.np_note_order.json`，不重命名笔记文件）
#[tauri::command]
fn reorder_note(
    app: tauri::AppHandle,
    note_path: String,
    anchor_note_path: String,
    before_anchor: bool,
) -> Result<(), String> {
    let root = get_notes_root(&app)?;
    let root_c = root.canonicalize().map_err(|e| format!("根目录无效: {}", e))?;
    let np = Path::new(note_path.trim());
    let ap = Path::new(anchor_note_path.trim());
    let np_c = np.canonicalize().map_err(|e| format!("源笔记无效: {}", e))?;
    let ap_c = ap.canonicalize().map_err(|e| format!("锚点笔记无效: {}", e))?;
    if !np_c.is_file() || !ap_c.is_file() {
        return Err("源或锚点不是有效文件".to_string());
    }
    let parent_n = np_c.parent().ok_or_else(|| "无效父目录".to_string())?;
    let parent_a = ap_c.parent().ok_or_else(|| "无效父目录".to_string())?;
    if parent_n != parent_a {
        return Err("只能在同一子文件夹内调整笔记顺序".to_string());
    }
    let d_n = path_depth_under_root(&root_c, &np_c)?;
    let d_a = path_depth_under_root(&root_c, &ap_c)?;
    if d_n != 3 || d_a != 3 {
        return Err("层级不匹配".to_string());
    }
    if np_c == ap_c {
        return Ok(());
    }
    let notebook_dir = parent_n;
    let disk: Vec<String> = fs::read_dir(notebook_dir)
        .map_err(|e| format!("读取目录失败: {}", e))?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if is_note_file_path(&p) {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .collect();
    let order_path = note_order_path(notebook_dir);
    let saved = read_string_order_file(&order_path);
    let merged = merge_order_names(&disk, saved.as_deref());
    let moved = np_c.file_name().unwrap().to_string_lossy();
    let anch = ap_c.file_name().unwrap().to_string_lossy();
    let new_order = reorder_names_in_list(&merged, moved.as_ref(), anch.as_ref(), before_anchor)?;
    write_string_order_file(&order_path, &new_order)?;
    Ok(())
}

/// 调整笔记根下两个第一层文件夹的显示顺序（写入 `.np_group_order.json`）
#[tauri::command]
fn reorder_notebook_group(
    app: tauri::AppHandle,
    group_path: String,
    anchor_group_path: String,
    before_anchor: bool,
) -> Result<(), String> {
    let root = get_notes_root(&app)?;
    let root_c = root.canonicalize().map_err(|e| format!("根目录无效: {}", e))?;
    let g = Path::new(group_path.trim());
    let anchor = Path::new(anchor_group_path.trim());
    let g_c = g.canonicalize().map_err(|e| format!("源文件夹无效: {}", e))?;
    let anchor_c = anchor.canonicalize().map_err(|e| format!("锚点文件夹无效: {}", e))?;
    if !g_c.is_dir() || !anchor_c.is_dir() {
        return Err("源或锚点不是有效文件夹".to_string());
    }
    if g_c.parent().map(|p| p != root_c).unwrap_or(true)
        || anchor_c.parent().map(|p| p != root_c).unwrap_or(true)
    {
        return Err("只能在笔记根目录下的第一层文件夹之间排序".to_string());
    }
    let d_g = path_depth_under_root(&root_c, &g_c)?;
    let d_a = path_depth_under_root(&root_c, &anchor_c)?;
    if d_g != 1 || d_a != 1 {
        return Err("层级不匹配".to_string());
    }
    if g_c == anchor_c {
        return Ok(());
    }
    let disk = list_group_folder_basenames_under_root(&root_c)?;
    let order_path = group_order_path(&root_c);
    let saved = read_string_order_file(&order_path);
    let merged = merge_order_names(&disk, saved.as_deref());
    let moved = g_c
        .file_name()
        .ok_or_else(|| "无效的源文件夹名".to_string())?
        .to_string_lossy();
    let anch = anchor_c
        .file_name()
        .ok_or_else(|| "无效的锚点文件夹名".to_string())?
        .to_string_lossy();
    let new_order = reorder_names_in_list(&merged, moved.as_ref(), anch.as_ref(), before_anchor)?;
    write_string_order_file(&order_path, &new_order)?;
    Ok(())
}

/// 用户输入的笔记名 → 安全的文件主名（去掉尾部 .html/.htm，禁止路径非法字符）
fn normalized_note_stem(raw: &str) -> Result<String, String> {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return Err("笔记名称不能为空".to_string());
    }
    let lower = s.to_ascii_lowercase();
    if lower.ends_with(".html") && s.len() >= 5 {
        s.truncate(s.len() - 5);
    } else if lower.ends_with(".htm") && s.len() >= 4 {
        s.truncate(s.len() - 4);
    }
    s = s.trim().to_string();
    if s.is_empty() {
        return Err("笔记名称无效".to_string());
    }
    const ILLEGAL: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if s.chars().any(|c| ILLEGAL.contains(&c)) {
        return Err("名称不能包含下列字符: \\ / : * ? \" < > |".to_string());
    }
    if s == "." || s == ".." {
        return Err("不能使用该文件名".to_string());
    }
    Ok(s)
}

// ========================================
// 命令：创建笔记（.html 文件；同一笔记本下文件名主名不可重复）
// 使用扁平参数，避免形参名为 `args` 时 Tauri 2 要求顶层键 `args` 导致前端 invoke 失败
// ========================================
#[tauri::command]
fn create_note(notebook_path: String, name: String) -> Result<Note, String> {
    let notebook_path = notebook_path.trim();
    if notebook_path.is_empty() {
        return Err("缺少必填参数 notebookPath".to_string());
    }

    let stem = normalized_note_stem(&name)?;

    let nb_dir = Path::new(notebook_path);
    if !nb_dir.is_dir() {
        return Err("笔记本目录不存在或不是文件夹".to_string());
    }

    let file_name = format!("{}.html", stem);
    let note_path = nb_dir.join(&file_name);

    if note_path.exists() {
        return Err("已存在同名笔记，请换一个名称".to_string());
    }

    let note_id = generate_id();

    // 富文本空文档（TipTap / ProseMirror）
    fs::write(&note_path, "<p></p>").map_err(|e| format!("创建笔记失败: {}", e))?;

    let modified_at = get_modified_time(&note_path);

    Ok(Note {
        id: note_id,
        name: remove_extension(&file_name),
        path: note_path.to_string_lossy().to_string(),
        content: Some(String::new()),
        modified_at,
    })
}

// ========================================
// 命令：加载三层树：文件夹（组）→ 文件夹（笔记本）→ 笔记
// ========================================
#[tauri::command]
fn load_sidebar_tree(app: tauri::AppHandle) -> Result<Vec<NoteGroup>, String> {
    let Some(root) = notes_storage_root_optional(&app)? else {
        return Ok(vec![]);
    };
    migrate_legacy_notebooks_to_default_stack(&root)?;
    let mut groups = Vec::new();
    let entries = fs::read_dir(&root).map_err(|e| format!("读取目录失败: {}", e))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("读取条目失败: {}", e))?.path();
        if !path.is_dir() {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if dir_name_ignored(name) {
            continue;
        }
        // 组目录下不应直接放笔记文件；若仍有则跳过（避免误解析）
        if has_direct_note_files(&path) {
            continue;
        }
        groups.push(load_group_from_path(&path)?);
    }
    sort_groups_by_order_file(&root, &mut groups)?;
    Ok(groups)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentCopyResult {
    /// 相对笔记本目录的路径，使用 `/`，用于写入 HTML
    pub relative_path: String,
    pub display_name: String,
}

/// 将用户选择的文件复制到「笔记同名 .attachments 目录」，并返回相对路径供写入正文
#[tauri::command]
fn copy_note_attachment(note_path: String, source_path: String) -> Result<AttachmentCopyResult, String> {
    let note_path = Path::new(note_path.trim());
    let source = Path::new(source_path.trim());
    if !note_path.is_file() {
        return Err("笔记文件不存在".to_string());
    }
    if !source.is_file() {
        return Err("源文件不存在或不是文件".to_string());
    }

    let parent = note_path.parent().ok_or("无效笔记路径")?;
    let stem = note_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("无效笔记文件名")?;

    let attach_dir = parent.join(format!("{}.attachments", stem));
    fs::create_dir_all(&attach_dir).map_err(|e| format!("创建附件目录失败: {}", e))?;

    let orig_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("attachment");
    let safe_orig = sanitize_attachment_filename(orig_name);
    let unique = generate_id();
    let dest_name = format!("{}_{}", unique, safe_orig);
    let dest_path = attach_dir.join(&dest_name);

    fs::copy(source, &dest_path).map_err(|e| format!("复制附件失败: {}", e))?;

    let relative_path = format!("{}.attachments/{}", stem, dest_name).replace('\\', "/");

    Ok(AttachmentCopyResult {
        relative_path,
        display_name: orig_name.to_string(),
    })
}

/// 解析笔记目录下的附件绝对路径并校验不得越出笔记本目录
fn resolve_note_attachment_file(note_path: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let rel = normalize_attachment_relative_path(relative_path)?;
    let parent = note_path.parent().ok_or("无效笔记路径")?;
    let full = parent.join(&rel);
    let full = full
        .canonicalize()
        .map_err(|_| "附件不存在或路径无效".to_string())?;
    let parent_canon = parent
        .canonicalize()
        .map_err(|_| "无效笔记目录".to_string())?;
    if !full.starts_with(&parent_canon) {
        return Err("非法附件路径".to_string());
    }
    Ok(full)
}

/// 用系统默认应用打开笔记附件（路径相对于笔记所在目录）
#[tauri::command]
fn open_note_attachment(note_path: String, relative_path: String) -> Result<(), String> {
    let note = Path::new(note_path.trim());
    let full = resolve_note_attachment_file(note, &relative_path)?;
    if !full.is_file() {
        return Err("附件不存在".to_string());
    }
    open::that(&full).map_err(|e| format!("打开附件失败: {}", e))?;
    Ok(())
}

/// 删除笔记附件磁盘文件（正文中的节点由前端删除）
#[tauri::command]
fn delete_note_attachment(note_path: String, relative_path: String) -> Result<(), String> {
    let note = Path::new(note_path.trim());
    let full = resolve_note_attachment_file(note, &relative_path)?;
    if !full.is_file() {
        return Err("附件不存在".to_string());
    }
    fs::remove_file(&full).map_err(|e| format!("删除附件失败: {}", e))?;
    Ok(())
}

// ========================================
// 命令：删除笔记本组（第一层）
// ========================================
#[tauri::command]
fn delete_notebook_group(path: String) -> Result<(), String> {
    let p = Path::new(path.trim());
    if !p.exists() {
        return Err("笔记本组不存在".to_string());
    }
    if !p.is_dir() {
        return Err("路径不是文件夹".to_string());
    }
    fs::remove_dir_all(p).map_err(|e| format!("删除笔记本组失败: {}", e))?;
    Ok(())
}

// ========================================
// 命令：删除笔记本文件夹（第二层叶子文件夹）
// ========================================
#[tauri::command]
fn delete_notebook(path: String) -> Result<(), String> {
    let notebook_path = Path::new(&path);
    
    if !notebook_path.exists() {
        return Err("笔记本不存在".to_string());
    }
    
    fs::remove_dir_all(notebook_path).map_err(|e| format!("删除笔记本失败: {}", e))?;
    Ok(())
}

// ========================================
// 命令：删除笔记
// ========================================
#[tauri::command]
fn delete_note(path: String) -> Result<(), String> {
    let note_path = Path::new(&path);
    
    if !note_path.exists() {
        return Err("笔记不存在".to_string());
    }

    fs::remove_file(note_path).map_err(|e| format!("删除笔记失败: {}", e))?;

    if let Some(dir) = attachment_dir_for_note_path(note_path) {
        if dir.is_dir() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
    Ok(())
}

// ========================================
// 命令：重命名笔记本组
// ========================================
#[tauri::command]
fn rename_notebook_group(old_path: String, new_name: String) -> Result<String, String> {
    let old_path = Path::new(&old_path);
    if !old_path.exists() {
        return Err("笔记本组不存在".to_string());
    }
    let n = sanitize_tree_folder_name(&new_name)?;
    let old_bn = old_path
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or("");
    let parent = old_path.parent().ok_or("无效路径")?;
    let new_bn = allocate_unique_folder_basename(parent, &n, Some(old_bn))?;
    let new_path = parent.join(&new_bn);
    if new_path != old_path {
        let disk = list_group_folder_basenames_under_root(parent)?;
        let merged = order_names_after_entry_renamed(
            &disk,
            &group_order_path(parent),
            old_bn,
            &new_bn,
        )?;
        fs::rename(old_path, &new_path).map_err(|e| format!("重命名笔记本组失败: {}", e))?;
        write_string_order_file(&group_order_path(parent), &merged)?;
    }
    Ok(new_path.to_string_lossy().to_string())
}

// ========================================
// 命令：重命名笔记本文件夹（第二层）
// ========================================
#[tauri::command]
fn rename_notebook(old_path: String, new_name: String) -> Result<String, String> {
    let old_path = Path::new(&old_path);
    
    if !old_path.exists() {
        return Err("笔记本不存在".to_string());
    }
    
    let parent = old_path.parent().ok_or("无效路径")?;
    let old_bn = old_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let n = sanitize_tree_folder_name(&new_name)?;
    let new_bn = allocate_unique_folder_basename(parent, &n, Some(old_bn))?;
    let new_path = parent.join(&new_bn);
    if new_path != old_path {
        let disk = list_notebook_folder_basenames(parent)?;
        let merged = order_names_after_entry_renamed(
            &disk,
            &notebook_order_path(parent),
            old_bn,
            &new_bn,
        )?;
        fs::rename(old_path, &new_path).map_err(|e| format!("重命名笔记本失败: {}", e))?;
        write_string_order_file(&notebook_order_path(parent), &merged)?;
    }
    Ok(new_path.to_string_lossy().to_string())
}

// ========================================
// 命令：重命名笔记
// ========================================
#[tauri::command]
fn rename_note(old_path: String, new_name: String) -> Result<String, String> {
    let old_path = Path::new(&old_path);
    
    if !old_path.exists() {
        return Err("笔记不存在".to_string());
    }
    
    let parent = old_path.parent().ok_or("无效路径")?;
    let stem = normalized_note_stem(&new_name)?;
    let ext = old_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| e == "txt" || e == "html" || e == "htm")
        .unwrap_or_else(|| "html".to_string());
    let new_file_name = format!("{}.{}", stem, ext);
    let new_path = parent.join(&new_file_name);

    if new_path != old_path && new_path.exists() {
        return Err("已存在同名笔记，请换一个名称".to_string());
    }
    if new_path == old_path {
        return Ok(new_path.to_string_lossy().to_string());
    }

    let old_fn = old_path
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or("无效笔记文件名")?;
    let disk = collect_note_filenames_in_dir(parent)?;
    let merged = order_names_after_entry_renamed(
        &disk,
        &note_order_path(parent),
        old_fn,
        new_file_name.as_str(),
    )?;

    let old_attach = attachment_dir_for_note_path(old_path);
    fs::rename(old_path, &new_path).map_err(|e| format!("重命名笔记失败: {}", e))?;
    write_string_order_file(&note_order_path(parent), &merged)?;

    if let Some(oa) = old_attach {
        if oa.is_dir() {
            if let Some(na) = attachment_dir_for_note_path(&new_path) {
                if !na.exists() {
                    let _ = fs::rename(&oa, &na);
                }
            }
        }
    }
    
    Ok(new_path.to_string_lossy().to_string())
}

/// 将 .txt 迁移为 .html 并写入富文本内容（删除原 txt）
/// 使用扁平参数，避免形参名为 `args` 时 Tauri IPC 要求顶层键 `args` 导致前端调用失败
#[tauri::command]
fn migrate_txt_to_html(txt_path: String, html_content: String) -> Result<String, String> {
    let txt = Path::new(&txt_path);
    if !txt.is_file() {
        return Err("原笔记文件不存在".to_string());
    }
    let stem = txt
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("无效文件名")?;
    let parent = txt.parent().ok_or("无效路径")?;
    let html_path = parent.join(format!("{}.html", stem));
    if html_path.exists() {
        return Err("目标 .html 已存在，无法迁移".to_string());
    }
    let old_fn = txt
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or("无效文件名")?;
    let new_fn = html_path
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or("无效文件名")?;
    let disk = collect_note_filenames_in_dir(parent)?;
    let merged = order_names_after_entry_renamed(
        &disk,
        &note_order_path(parent),
        old_fn,
        new_fn,
    )?;
    fs::write(&html_path, &html_content).map_err(|e| format!("写入 .html 失败: {}", e))?;
    fs::remove_file(txt).map_err(|e| format!("删除原 .txt 失败: {}", e))?;
    write_string_order_file(&note_order_path(parent), &merged)?;
    Ok(html_path.to_string_lossy().to_string())
}

/// 笔记标准路径为「…/组文件夹/笔记本文件夹/笔记文件」；取最后三段做匹配，避免 Windows 前缀、`canonicalize` 差异导致与笔记根拼接失败。
fn last_three_note_path_components(path: &Path) -> Option<Vec<String>> {
    let v: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(x) => Some(x.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if v.len() < 3 {
        return None;
    }
    Some(v[v.len() - 3..].to_vec())
}

fn note_relative_segments_match_stale(stale_parts: &[String], cand_parts: &[String]) -> bool {
    if stale_parts.len() != cand_parts.len() || stale_parts.is_empty() {
        return false;
    }
    let last = stale_parts.len() - 1;
    for i in 0..last {
        let sd = display_name_from_tree_folder_basename(&stale_parts[i]);
        let cd = display_name_from_tree_folder_basename(&cand_parts[i]);
        if sd != cd {
            return false;
        }
    }
    stale_parts[last].eq_ignore_ascii_case(&cand_parts[last])
}

fn collect_all_note_paths_under_notes_root(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("读取目录失败: {}", e))?;
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if dir_name_ignored(name) {
                continue;
            }
            collect_all_note_paths_under_notes_root(&p, out)?;
        } else if is_note_file_path(&p) {
            out.push(p);
        }
    }
    Ok(())
}

/// 侧栏仍缓存「带 ID 的旧路径」而用户已在资源管理器里把组/笔记本文件夹改成纯名称时，按展示名 + 文件名在磁盘上反查唯一真实路径。
#[tauri::command]
fn resolve_note_file_path(app: tauri::AppHandle, stale_path: String) -> Result<Option<String>, String> {
    let Some(root) = notes_storage_root_optional(&app)? else {
        return Ok(None);
    };
    let stale = PathBuf::from(stale_path.trim());
    if stale.is_file() {
        let p = stale
            .canonicalize()
            .unwrap_or_else(|_| stale.clone());
        return Ok(Some(p.to_string_lossy().into_owned()));
    }
    let stale_rel = match last_three_note_path_components(&stale) {
        Some(r) => r,
        None => return Ok(None),
    };
    let mut all: Vec<PathBuf> = Vec::new();
    collect_all_note_paths_under_notes_root(&root, &mut all)?;
    let mut matches: Vec<PathBuf> = Vec::new();
    for cand in all {
        if let Some(crel) = last_three_note_path_components(&cand) {
            if note_relative_segments_match_stale(&stale_rel, &crel) {
                matches.push(cand);
            }
        }
    }
    if matches.is_empty() {
        return Ok(None);
    }
    if matches.len() > 1 {
        return Err(format!(
            "找到 {} 条可能路径（展示名与文件名重复），请在应用内重命名使路径唯一，或刷新侧栏后重选",
            matches.len()
        ));
    }
    let p = matches[0].clone();
    Ok(Some(
        p.canonicalize()
            .unwrap_or(p)
            .to_string_lossy()
            .into_owned(),
    ))
}

// ========================================
// 命令：读取文件内容
// ========================================
#[tauri::command]
fn read_file(path: String) -> Result<String, String> {
    let file_path = Path::new(&path);
    
    if !file_path.exists() {
        return Err("文件不存在".to_string());
    }
    
    fs::read_to_string(file_path).map_err(|e| format!("读取文件失败: {}", e))
}

// ========================================
// 命令：保存文件内容
// ========================================
#[tauri::command]
fn write_file(path: String, content: String) -> Result<(), String> {
    let file_path = Path::new(&path);
    
    fs::write(file_path, content).map_err(|e| format!("保存文件失败: {}", e))
}

// ========================================
// 命令：打开外部 txt 文件
// ========================================
#[tauri::command]
fn open_external_file(path: String) -> Result<Note, String> {
    let file_path = Path::new(&path);
    
    if !file_path.exists() {
        return Err("文件不存在".to_string());
    }
    
    if !file_path.is_file() {
        return Err("路径不是文件".to_string());
    }
    
    let ext_ok = file_path.extension().and_then(|e| e.to_str()).map(|e| {
        let e = e.to_ascii_lowercase();
        e == "txt" || e == "html" || e == "htm"
    }).unwrap_or(false);

    if !ext_ok {
        return Err("只支持打开 .txt / .html 文件".to_string());
    }
    
    let file_name = file_path.file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("Untitled")
        .to_string();
    
    let modified_at = get_modified_time(file_path);
    
    Ok(Note {
        id: generate_id(),
        name: file_name,
        path: path,
        content: None,
        modified_at,
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.starts_with(src) {
        return Err("不能导出到源文件夹自身或其子路径下".to_string());
    }
    fs::create_dir_all(dst).map_err(|e| format!("创建目标目录失败: {}", e))?;
    for entry in fs::read_dir(src).map_err(|e| format!("读取源目录失败: {}", e))? {
        let entry = entry.map_err(|e| format!("{}", e))?;
        let from = entry.path();
        let name = entry.file_name();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("复制文件失败: {}", e))?;
        }
    }
    Ok(())
}

/// 从旧版「用户文档\MyLocalNotes」迁移到 Windows 下的 `E:\notepad`（仅当新根目录为空、旧目录存在且有内容时）。
fn maybe_migrate_legacy_my_local_notes(app: &tauri::AppHandle, new_root: &Path) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, new_root);
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        let doc_dir = match app.path().document_dir() {
            Ok(p) => p,
            Err(_) => return Ok(()),
        };
        let old_root = doc_dir.join("MyLocalNotes");
        if !old_root.is_dir() {
            return Ok(());
        }
        if old_root
            .canonicalize()
            .ok()
            .zip(new_root.canonicalize().ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false)
        {
            return Ok(());
        }
        let new_empty = fs::read_dir(new_root)
            .map_err(|e| format!("读取笔记根目录失败: {}", e))?
            .flatten()
            .all(|e| dir_name_ignored(e.file_name().to_str().unwrap_or("")));
        if !new_empty {
            return Ok(());
        }
        let mut moved_any = false;
        for entry in fs::read_dir(&old_root).map_err(|e| format!("读取旧笔记目录失败: {}", e))? {
            let entry = entry.map_err(|e| format!("{}", e))?;
            let name = entry.file_name();
            let s = name.to_str().unwrap_or("");
            if dir_name_ignored(s) {
                continue;
            }
            let from = entry.path();
            let to = new_root.join(&name);
            if to.exists() {
                return Err(format!(
                    "迁移中止：E:\\notepad 下已存在 {:?}，与旧数据冲突，请手动处理后重试。",
                    to
                ));
            }
            if from.is_dir() {
                copy_dir_recursive(&from, &to)?;
            } else if from.is_file() {
                if let Some(p) = to.parent() {
                    fs::create_dir_all(p).map_err(|e| format!("{}", e))?;
                }
                fs::copy(&from, &to).map_err(|e| format!("迁移复制失败: {}", e))?;
            }
            moved_any = true;
        }
        if moved_any {
            fs::remove_dir_all(&old_root).map_err(|e| {
                format!(
                    "数据已复制到 {}，但无法删除旧目录 {}（请手动删除以释放 C 盘）: {}",
                    new_root.display(),
                    old_root.display(),
                    e
                )
            })?;
        }
        Ok(())
    }
}

/// 在系统文件管理器中显示（Windows：选中文件或打开文件夹）
#[tauri::command]
fn reveal_path_in_system(path: String) -> Result<(), String> {
    let p = Path::new(path.trim());
    if !p.exists() {
        return Err("路径不存在".to_string());
    }
    let abs = p
        .canonicalize()
        .map_err(|e| format!("无法解析路径: {}", e))?;

    #[cfg(target_os = "windows")]
    {
        let win = abs.to_string_lossy().replace('/', "\\");
        if abs.is_file() {
            let arg = format!("/select,{}", win);
            Command::new("explorer")
                .arg(arg)
                .spawn()
                .map_err(|e| format!("打开资源管理器失败: {}", e))?;
        } else {
            Command::new("explorer")
                .arg(win)
                .spawn()
                .map_err(|e| format!("打开资源管理器失败: {}", e))?;
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        if abs.is_file() {
            Command::new("open")
                .arg("-R")
                .arg(&abs)
                .spawn()
                .map_err(|e| format!("打开 Finder 失败: {}", e))?;
        } else {
            Command::new("open")
                .arg(&abs)
                .spawn()
                .map_err(|e| format!("打开 Finder 失败: {}", e))?;
        }
        return Ok(());
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let dir = if abs.is_file() {
            abs.parent().ok_or_else(|| "无效路径".to_string())?
        } else {
            &abs
        };
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("打开文件管理器失败: {}", e))?;
        Ok(())
    }
}

/// 导出：源为文件则复制到目标文件路径；源为文件夹则递归复制到目标文件夹路径（目标须不存在）
#[tauri::command]
fn export_file_or_directory(from_path: String, to_path: String) -> Result<(), String> {
    let from = Path::new(from_path.trim());
    let to = Path::new(to_path.trim());
    if !from.exists() {
        return Err("源路径不存在".to_string());
    }
    if to.exists() {
        return Err("目标位置已存在同名项，请另选路径".to_string());
    }
    if from.is_file() {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}", e))?;
        }
        fs::copy(from, to).map_err(|e| format!("复制失败: {}", e))?;
        return Ok(());
    }
    if from.is_dir() {
        copy_dir_recursive(from, to)?;
        return Ok(());
    }
    Err("源不是文件或文件夹".to_string())
}

/// 在系统默认浏览器或邮件客户端中打开 `http`/`https`/`mailto` 链接（Tauri WebView 内点击 `<a>` 时由前端调用）
#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let u = url.trim();
    if u.is_empty() {
        return Err("链接为空".to_string());
    }
    let allowed = u.starts_with("http://")
        || u.starts_with("https://")
        || u.starts_with("mailto:");
    if !allowed {
        return Err("不支持的链接协议".to_string());
    }
    open::that(u).map_err(|e| format!("打开链接失败: {}", e))?;
    Ok(())
}

// ========================================
// 主函数
// ========================================

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            set_notes_storage_root,
            create_notebook_group,
            create_notebook_in_group,
            create_note,
            move_notebook_to_group,
            move_note_to_notebook,
            reorder_notebook,
            reorder_note,
            reorder_notebook_group,
            load_sidebar_tree,
            delete_notebook_group,
            delete_notebook,
            delete_note,
            rename_notebook_group,
            rename_notebook,
            rename_note,
            resolve_note_file_path,
            read_file,
            write_file,
            migrate_txt_to_html,
            open_external_file,
            copy_note_attachment,
            open_note_attachment,
            delete_note_attachment,
            reveal_path_in_system,
            export_file_or_directory,
            open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
