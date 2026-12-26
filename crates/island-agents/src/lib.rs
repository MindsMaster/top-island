pub mod hub;
pub mod server;
pub mod setup;

pub use hub::{AgentSession, AgentTool};
pub use server::{Host, PlannerCall, Server};

/// 仅 0.1.0 的接入程序使用
pub const PORT: u16 = 42849;
pub const TOKEN: &str = "top-island-agents-v1";
