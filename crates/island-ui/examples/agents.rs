use island_agents::hub::Phase;
use island_agents::{AgentSession, AgentTool, PlannerCall};
use island_core::MusicState;
use island_state::{Event, Page};
use island_ui::headless::agents_sample::{count, more, session, show, work, LONG, STAGES};
use island_ui::headless::{draw, film, Stage, Step};
use serde_json::json;

const VERY_LONG: &str =
    "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目然后重新生成索引文件再清理临时目录";

const STATES: [Step; 35] = [
    ("小步", |s| panel(s, vec![work()])),
    ("没有数量", |s| {
        panel(
            s,
            vec![AgentSession {
                count: None,
                ..work()
            }],
        );
    }),
    ("两行标题", |s| {
        panel(s, vec![named("修复登录后偶尔跳回首页的问题")])
    }),
    ("很长的步骤名", |s| panel(s, vec![named(VERY_LONG)])),
    ("很长的英文", |s| {
        panel(
            s,
            vec![named(
                "src/modules/notifications/providers/windows/ToastActivation.ts",
            )],
        );
    }),
    ("十二步", |s| {
        let mut one = session(1, "top-island", LONG, 5);
        one.count = count(12, 30, "个文件");
        panel(s, vec![one]);
    }),
    ("只有一步", |s| {
        let mut one = session(1, "top-island", "编写说明文档", 1);
        one.count = count(5, 12, "页");
        panel(s, vec![one]);
    }),
    ("没有步骤", |s| {
        let mut one = session(1, "top-island", "", 1);
        one.detail = "编辑 session.ts".into();
        panel(s, vec![one]);
        s.run(1100);
    }),
    ("思考中", |s| {
        panel(s, vec![session(1, "top-island", "", 1)])
    }),
    ("用了很久", |s| {
        s.data(|store, cx| show(store, vec![work()], 95, cx));
        s.open(Page::Agents);
    }),
    ("等待授权", |s| {
        panel(s, vec![asks("permission", "运行 pnpm test")])
    }),
    ("等待回答", |s| {
        panel(s, vec![asks("question", "是否保留旧登录凭证？")]);
    }),
    ("等待确认计划", |s| {
        panel(s, vec![asks("plan", "修改接口并兼容旧凭证")]);
    }),
    ("等待 没有数量", |s| {
        let one = asks("permission", "运行 pnpm test");
        panel(s, vec![AgentSession { count: None, ..one }]);
    }),
    ("完成", |s| panel(s, vec![finished()])),
    ("没有更新", |s| {
        panel(s, vec![work()]);
        s.data(|store, cx| {
            let one = AgentSession {
                active_at: store.ms(cx) - 7 * 60_000,
                ..work()
            };
            store.receive(Event::AgentSessions(vec![one]), cx);
        });
        s.settle();
    }),
    ("两个来源", |s| panel(s, mixed())),
    ("同项目三个会话", |s| panel(s, twins())),
    ("会话有名字", |s| {
        let mut list = many(4);
        list[1].title = "修复菜单错位".into();
        list[2].title = "整理第三季度的发布说明".into();
        list[3].title = "Payment retry backoff".into();
        panel(s, list);
    }),
    ("四个会话", |s| panel(s, many(4))),
    ("六个会话", |s| panel(s, many(6))),
    ("六个会话 两行标题", |s| {
        let mut list = many(6);
        list[0] = named("修复登录后偶尔跳回首页的问题");
        panel(s, list);
    }),
    ("六个会话 滚到底", |s| {
        panel(s, many(6));
        let at = s.center("bar-3");
        s.wheel(at, 9.0);
        s.away();
        s.settle();
    }),
    ("六个会话 停在一行上", |s| {
        panel(s, many(6));
        let at = s.center("bar-3");
        s.point_to(at);
        s.settle();
    }),
    ("一个在等", |s| {
        let mut list = many(5);
        ask(&mut list[2], "permission", "运行 pnpm test");
        panel(s, list);
    }),
    ("有被拦截的", |s| panel(s, vec![denied()])),
    ("点开被拦截的", |s| {
        panel(s, vec![denied()]);
        press(s, "denied");
        s.away();
        s.settle();
    }),
    ("空", |s| panel(s, vec![])),
    ("胶囊 进行中", |s| {
        silence(s);
        cap(s, vec![work()]);
    }),
    ("胶囊 十二步", |s| {
        silence(s);
        cap(s, vec![session(1, "top-island", LONG, 5)]);
    }),
    ("胶囊 等待", |s| {
        cap(s, vec![asks("permission", "运行 pnpm test")])
    }),
    ("胶囊 等待 停上去", |s| {
        let mut list = mixed();
        ask(&mut list[0], "question", "是否保留旧登录凭证？");
        cap(s, list);
        hover(s);
    }),
    ("胶囊 完成", |s| {
        cap(s, vec![work()]);
        s.data(|store, cx| show(store, vec![finished()], 0, cx));
        s.settle();
    }),
    ("胶囊 已连接", |s| {
        cap(s, vec![]);
        link(s);
        s.settle();
    }),
    ("胶囊 改了待办", |s| {
        cap(s, vec![]);
        edit(s);
        s.settle();
    }),
];

const MOTIONS: [Step; 11] = [
    ("展开", |s| {
        silence(s);
        cap(s, vec![work()]);
        press(s, "pill");
    }),
    ("收回", |s| {
        silence(s);
        panel(s, vec![work()]);
        s.keys("escape");
    }),
    ("推进一步", |s| {
        panel(s, vec![work()]);
        let next = AgentSession {
            step: 3,
            count: None,
            ..work()
        };
        send(s, vec![next]);
    }),
    ("计划变多", |s| {
        panel(s, vec![work()]);
        send(s, vec![longer()]);
    }),
    ("计划变少", |s| {
        panel(s, vec![longer()]);
        send(s, vec![work()]);
    }),
    ("做完", |s| {
        panel(s, vec![work()]);
        send(s, vec![finished()]);
    }),
    ("换主任务", |s| {
        panel(s, many(6));
        press(s, "bar-3");
    }),
    ("清空", |s| {
        panel(s, many(4));
        send(s, vec![]);
    }),
    ("胶囊 推进一步", |s| {
        silence(s);
        cap(s, vec![work()]);
        let next = AgentSession {
            step: 3,
            count: None,
            ..work()
        };
        send(s, vec![next]);
    }),
    ("胶囊 做完", |s| {
        silence(s);
        cap(s, vec![work()]);
        send(s, vec![finished()]);
    }),
    ("胶囊 撤销", |s| {
        silence(s);
        cap(s, vec![work()]);
        edit(s);
        s.settle();
        press(s, "undo");
    }),
];

fn named(name: &str) -> AgentSession {
    let mut one = work();
    one.stages[1] = name.into();
    one.detail = name.into();
    one
}

fn ask(one: &mut AgentSession, kind: &str, detail: &str) {
    one.phase = Phase::Waiting;
    one.ask = kind.into();
    one.detail = detail.into();
}

fn asks(kind: &str, detail: &str) -> AgentSession {
    let mut one = work();
    ask(&mut one, kind, detail);
    one
}

fn finished() -> AgentSession {
    AgentSession {
        phase: Phase::Idle,
        detail: String::new(),
        ..session(1, "top-island", STAGES, 5)
    }
}

fn longer() -> AgentSession {
    let stages = STAGES.replace("更新文档", "兼容旧登录凭证 处理登录过期 更新文档");
    AgentSession {
        count: work().count,
        ..session(1, "top-island", &stages, 2)
    }
}

fn denied() -> AgentSession {
    AgentSession {
        denied: vec!["删除 dist 目录".into(), "推送到 master".into()],
        ..work()
    }
}

fn mixed() -> Vec<AgentSession> {
    let mut list = many(2);
    list[1].source = "Codex".into();
    list
}

fn twins() -> Vec<AgentSession> {
    let mut list = mixed();
    let mut twin = session(3, "top-island", "整理翻译 补充待办测试 运行测试", 2);
    twin.count = count(2, 5, "处");
    list.push(twin);
    list
}

fn many(n: usize) -> Vec<AgentSession> {
    std::iter::once(work()).chain(more()).take(n).collect()
}

/// 放歌时音乐占着胶囊
fn silence(s: &mut Stage) {
    s.data(|store, cx| store.receive(Event::Music(MusicState::default()), cx));
    s.run(5000);
}

fn panel(s: &mut Stage, list: Vec<AgentSession>) {
    s.data(|store, cx| show(store, list, 12, cx));
    s.open(Page::Agents);
}

fn cap(s: &mut Stage, list: Vec<AgentSession>) {
    s.data(|store, cx| {
        store.receive(Event::AgentTools(vec![]), cx);
        show(store, list, 12, cx);
    });
    s.settle();
}

fn send(s: &mut Stage, list: Vec<AgentSession>) {
    s.data(|store, cx| {
        let now = store.ms(cx);
        let live = |s: AgentSession| AgentSession {
            active_at: now,
            updated_at: now,
            ..s
        };
        let list = list.into_iter().map(live).collect();
        store.receive(Event::AgentSessions(list), cx);
    });
}

fn link(s: &mut Stage) {
    let tool = AgentTool {
        id: "codex".into(),
        name: "Codex".into(),
        online: true,
    };
    s.data(|store, cx| store.receive(Event::AgentTools(vec![tool]), cx));
}

fn edit(s: &mut Stage) {
    let call = PlannerCall {
        id: 1,
        source: "Codex".into(),
        name: "edit_planner".into(),
        args: json!({ "todos": [{ "text": "迁移旧存档格式" }] }),
        allow: island_agents::server::Allow {
            tasks: true,
            alarms: true,
        },
    };
    s.data(|store, cx| store.receive(Event::Planner(call), cx));
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn hover(s: &mut Stage) {
    let at = s.center("pill");
    s.point_to(at);
    s.settle();
}

fn main() -> gpui::Result<()> {
    draw("agents", &STATES)?;
    film("agents", &MOTIONS)
}
