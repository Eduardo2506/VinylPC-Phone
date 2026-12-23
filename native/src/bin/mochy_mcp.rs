//! Console stdio MCP bridge binary for Mochy Desktop (`mochy-mcp`).

fn main() {
    if let Err(err) = mochy_native::run_mcp_bridge() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
