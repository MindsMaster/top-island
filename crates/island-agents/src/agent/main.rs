mod link;
mod mcp;
mod planner;
mod procs;
mod session;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mcp") => mcp::serve(args.iter().any(|a| a == "--hooks")),
        Some("hook") => {
            if let Some(event) = args.get(1) {
                link::send_hook(event);
            }
            // 多数工具要求输出是 JSON
            println!("{{}}");
        }
        Some("test") => {
            if link::send_test() {
                println!("ok: Top Island received the test message");
            } else {
                println!("failed: Top Island is not running or did not answer");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!(
                "usage: top-island-agent <mcp [--hooks] | hook <turn|waiting|resume|stop> | test>"
            );
            std::process::exit(2);
        }
    }
}
