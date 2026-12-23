//! Console stdio MCP bridge binary for Vinyl (`vinyl-mcp`).

fn main() {
    if let Err(err) = vinyl_native::run_mcp_bridge() {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
