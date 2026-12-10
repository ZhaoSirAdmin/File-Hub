fn main() {
    println!("cargo:rerun-if-changed=web");
    tauri_build::build();

    // tauri 的构建脚本会给出 cargo:dev=...。没有 `tauri/custom-protocol` 特性时它就是 true，
    // 这时打出来的 exe 会去连 http://localhost:1420（开发服务器），双击只会看到空白窗口。
    // 记成 cfg 供 lib.rs 判断，避免以后又用裸 cargo build 打出坏包。
    let dev = std::env::var("DEP_TAURI_DEV")
        .map(|v| v == "true")
        .unwrap_or(false);
    println!("cargo:rustc-check-cfg=cfg(dev_build)");
    if dev {
        println!("cargo:rustc-cfg=dev_build");
    }
}
