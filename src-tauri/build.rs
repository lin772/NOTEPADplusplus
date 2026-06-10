fn main() {
    // Windows 嵌入的 exe 图标来自 `icons/icon.ico`（见 `target/*/build/*/out/resource.rc`）。
    // `tauri_build` 默认的 rerun 条件未包含该 ico，若只更新图标而不改 `tauri.conf.json`，
    // 增量构建可能跳过 windres，导致资源管理器仍显示旧图标。
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/32x32.png");
    println!("cargo:rerun-if-changed=icons/128x128.png");
    println!("cargo:rerun-if-changed=icons/128x128@2x.png");
    tauri_build::build();
}
