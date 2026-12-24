use std::time::Duration;

use gpui::Context;
use island_agents::hub::{Count, Phase};
use island_agents::AgentSession;
use island_state::Now;
use jiff::ToSpan;

use crate::Store;

pub const STAGES: &str = "梳理登录流程 修改登录接口 补充登录测试 更新文档 运行完整检查";
pub const LONG: &str = "分析存档结构 确定新格式 实现读取 实现保存 迁移旧存档 校验损坏存档 接入自动保存 修改设置页 补充测试 大存档压测 更新文档 运行完整检查";

/// 步骤名以空格分开
pub fn session(id: u64, project: &str, stages: &str, step: usize) -> AgentSession {
    AgentSession {
        id,
        source: "Claude Code".into(),
        project: project.into(),
        phase: Phase::Working,
        stages: stages.split_whitespace().map(String::from).collect(),
        step,
        turn_at: 1,
        ..Default::default()
    }
}

pub fn count(done: u32, total: u32, unit: &str) -> Option<Count> {
    Some(Count {
        done,
        total,
        unit: unit.into(),
    })
}

/// 正在做第二步 3/8
pub fn work() -> AgentSession {
    AgentSession {
        detail: "编辑 session.ts".into(),
        count: count(3, 8, "小步"),
        ..session(1, "top-island", STAGES, 2)
    }
}

pub fn more() -> Vec<AgentSession> {
    let with = |mut s: AgentSession, count| {
        s.count = count;
        s
    };
    vec![
        with(
            session(2, "deviceout", "定位菜单问题 修复菜单 运行测试", 2),
            count(1, 4, "处"),
        ),
        with(session(3, "side-scroller", LONG, 5), count(1, 30, "个文件")),
        with(
            session(4, "spine-converter", "整理接口 编写说明文档", 2),
            count(1, 12, "页"),
        ),
        session(5, "life", "归类照片 更新目录", 1),
        with(
            session(6, "ui-standards", "核对文案 修改示例 检查链接", 3),
            count(2, 9, "处"),
        ),
    ]
}

pub fn show(store: &mut Store, list: Vec<AgentSession>, minutes: i64, cx: &mut Context<Store>) {
    let ms = store.ms(cx);
    let list: Vec<_> = list
        .into_iter()
        .map(|s| AgentSession {
            updated_at: ms - s.id as i64,
            active_at: ms - s.id as i64,
            ..s
        })
        .collect();
    let first = |stages: &[&str]| {
        let first = |s: &AgentSession| AgentSession {
            phase: Phase::Working,
            stages: stages.iter().map(|s| s.to_string()).collect(),
            step: 1,
            count: None,
            ..s.clone()
        };
        list.iter().map(first).collect::<Vec<_>>()
    };
    let (turn, begun) = (first(&[]), first(&["读取代码", "开始"]));
    store.act(cx, |model, now, _| {
        let ago = |minutes: i64| Now {
            wall: now.wall.saturating_sub(minutes.minutes()),
            mono: now.mono + -minutes * 60_000,
            awake: now.awake - Duration::from_secs(minutes as u64 * 60),
        };
        let begin = &ago(minutes);
        model.agents.set_sessions(Vec::new(), begin);
        model.agents.set_sessions(turn, begin);
        model.agents.set_sessions(begun, begin);
        model.agents.set_sessions(list.clone(), begin);
        for minute in (0..minutes).rev() {
            model.agents.tick(&ago(minute));
        }
        model.agents.set_sessions(list, now);
        model.agents.tick(now);
    });
}

pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    show(store, vec![work()], 12, cx);
}
