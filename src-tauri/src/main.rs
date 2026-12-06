// No console window in release builds. STDIO still works when an MCP client launches the exe
// with redirected pipes; `--cli` writes to pipes too, or attaches to the terminal it was started from.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Command-line mode: every MCP tool as a command, JSON result on stdout.
    if let Some(i) = args.iter().position(|a| a == "--cli") {
        std::process::exit(finishline_lib::cli::run(&args[i + 1..]));
    }
    if args.iter().any(|a| a == "--mcp-stdio") {
        let ws = args.iter().position(|a| a == "--workspace").and_then(|i| args.get(i + 1)).cloned();
        if let Err(e) = finishline_lib::mcp::stdio::run(ws) {
            eprintln!("[finishline-mcp] fatal: {e}");
            std::process::exit(1);
        }
        return;
    }
    finishline_lib::run_app();
}
