use clap::ValueEnum;

/// CLI override for selecting the debugger backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum BackendOverride {
    /// Use `lldb-dap`.
    Lldb,
    /// Use `gdb -i dap`.
    Gdb,
}
