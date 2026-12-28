use std::fmt::Display;

use gpui::SharedString;

use island_state::Lang;

macro_rules! strings {
    ($($name:ident $(($arg:ident))? => $zh:literal, $en:literal;)*) => {
        $(strings!(@one $name $(($arg))? $zh, $en);)*
    };
    (@one $name:ident $zh:literal, $en:literal) => {
        pub fn $name(lang: Lang) -> &'static str {
            match lang {
                Lang::Zh => $zh,
                Lang::En => $en,
            }
        }
    };
    (@one $name:ident ($arg:ident) $zh:literal, $en:literal) => {
        pub fn $name(lang: Lang, $arg: impl Display) -> SharedString {
            match lang {
                Lang::Zh => format!($zh),
                Lang::En => format!($en),
            }
            .into()
        }
    };
}

macro_rules! codes {
    ($($code:literal => $zh:literal, $en:literal;)*) => {
        /// WMO 天气代码
        pub fn weather_code(lang: Lang, code: impl Into<i64>) -> &'static str {
            match (code.into(), lang) {
                $(($code, Lang::Zh) => $zh, ($code, Lang::En) => $en,)*
                _ => weather_unknown(lang),
            }
        }
    };
}

strings! {
    weather_loading => "加载中…", "Loading…";
    weather_unknown => "未知天气", "Unknown";
    weather_fetch_error => "天气加载失败", "Couldn't load weather";
    weather_now => "现在", "Now";
    weather_today => "今天", "Today";
    weather_rain => "降水", "Precip.";
    weather_tomorrow => "明天", "Tomorrow";
    weather_week => "7 天", "7 days";
    weather_weekday(name) => "周{name}", "{name}";
    weather_more => "更多", "More";
    weather_air => "空气质量", "Air quality";
    weather_hour(hour) => "{hour}时", "{hour}";
    weather_hours(n) => "{n} 小时", "{n} h";
    weather_warmer(by) => "明天升温 {by}°", "Up {by}° tomorrow";
    weather_cooler(by) => "明天降温 {by}°", "Down {by}° tomorrow";
    weather_feels => "体感", "Feels like";
    weather_humidity => "湿度", "Humidity";
    weather_wind => "风力", "Wind";
    weather_uv => "紫外线", "UV";
    weather_sunrise => "日出", "Sunrise";
    weather_sunset => "日落", "Sunset";
    weather_visibility => "能见度", "Visibility";
    music_not_playing => "未在播放", "Not playing";
    music_prev => "上一首", "Previous";
    music_play => "播放", "Play";
    music_pause => "暂停", "Pause";
    music_next => "下一首", "Next";
    tasks_new_placeholder => "添加待办", "Add task";
    tasks_todo => "未完成", "To do";
    tasks_finished => "已完成", "Done";
    tasks_none_finished => "暂无已完成待办", "No completed tasks";
    task_restore => "标为未完成", "Mark incomplete";
    task_complete => "标为已完成", "Mark complete";
    calendar_all_day => "全天", "All day";
    calendar_week => "周", "Week";
    calendar_month => "月", "Month";
    calendar_new_placeholder => "添加日程", "Add event";
    calendar_prev => "上一页", "Previous";
    calendar_next => "下一页", "Next";
    clipboard_refresh => "读取剪贴板", "Read clipboard";
    clipboard_clear => "清空", "Clear all";
    clipboard_search => "搜索", "Search";
    clipboard_no_match => "未找到记录", "No matches";
    clipboard_empty => "暂无记录", "No history";
    clipboard_copied => "已复制", "Copied";
    clipboard_open => "打开", "Open";
    clipboard_compose => "写邮件", "Compose email";
    clipboard_open_web => "打开网页", "Open page";
    clipboard_pin => "固定", "Pin";
    clipboard_unpin => "取消固定", "Unpin";
    clipboard_delete => "删除", "Delete";
    nav_weather => "天气", "Weather";
    nav_music => "音乐", "Music";
    nav_agents => "Agents", "Agents";
    nav_tasks => "待办", "Tasks";
    nav_calendar => "日历", "Calendar";
    nav_alarm => "闹钟", "Alarm";
    alarm_start => "开始", "Start";
    alarm_typing => "输入分钟数", "Enter minutes";
    alarm_pause => "暂停", "Pause";
    alarm_resume => "继续", "Resume";
    alarm_cancel => "取消", "Cancel";
    alarm_stop => "停止", "Stop";
    alarm_snooze => "延后 10 分钟", "Snooze 10 min";
    alarm_add => "添加闹钟", "Add alarm";
    alarm_sound => "铃声", "Sound";
    alarm_minutes => "分钟", "minutes";
    alarm_sound_custom => "自定义…", "Custom…";
    alarm_label_placeholder => "闹钟名称", "Alarm name";
    alarm_save => "保存", "Save";
    alarm_everyday => "每天", "Every day";
    alarm_workdays => "工作日", "Mon–Fri";
    alarm_weekend => "周末", "Weekend";
    nav_clipboard => "剪贴板", "Clipboard";
    nav_messages => "消息", "Messages";
    messages_empty => "暂无消息", "No messages";
    messages_clear => "清空", "Clear all";
    messages_delete => "删除", "Delete";
    messages_off => "通知未开启", "Notifications are off";
    messages_turn_on => "开启", "Turn on";
    notify_open_failed => "无法打开来源应用", "Couldn't open the app";
    open_failed_link => "无法打开链接", "Couldn't open the link";
    open_failed_file => "无法打开文件", "Couldn't open the file";
    open_failed_folder => "无法打开文件夹", "Couldn't open the folder";
    open_settings => "设置", "Settings";
    quit => "退出", "Quit";
    quit_ask => "退出 Top Island？", "Quit Top Island?";
    settings_close => "关闭", "Close";
    settings_general => "通用", "General";
    settings_appearance => "外观", "Appearance";
    settings_about => "关于", "About";
    settings_data_title => "应用数据", "App data";
    settings_update_title => "软件更新", "Software update";
    settings_reset_error => "清除失败，请重试", "Couldn't clear data. Try again.";
    settings_theme => "主题", "Theme";
    settings_theme_dark => "深色", "Dark";
    settings_theme_light => "浅色", "Light";
    settings_auto => "跟随系统", "System";
    settings_weather => "天气", "Weather";
    weather_auto => "自动定位", "Detect location";
    weather_manage_cities => "管理城市…", "Manage cities…";
    weather_cities => "我的城市", "My cities";
    weather_search => "添加城市", "Add city";
    weather_searching => "搜索中…", "Searching…";
    weather_search_failed => "搜索失败，请检查网络", "Search failed. Check your connection.";
    weather_search_empty => "未找到城市", "City not found";
    weather_city_remove(name) => "删除 {name}", "Remove {name}";
    weather_city_move(name) => "拖动调整 {name} 的顺序", "Drag to reorder {name}";
    settings_language => "语言", "Language";
    settings_auto_launch => "开机启动", "Launch at startup";
    settings_check_update => "检查更新", "Check for updates";
    settings_update_checking => "检查中…", "Checking…";
    settings_update_latest => "已是最新版本", "Up to date";
    settings_update_available(version) => "正在下载 {version}…", "Downloading {version}…";
    settings_update_downloaded(version) => "新版本 {version} 已下载", "Version {version} downloaded";
    settings_update_error => "检查更新失败，请重试", "Check failed";
    settings_install_error => "安装失败，请重试", "Couldn't install. Try again.";
    settings_update_dev => "开发版", "Development build";
    settings_display_monitor => "显示器", "Monitor";
    settings_island_scale => "大小", "Size";
    settings_hidden_peek => "隐藏后露出高度", "Visible height when hidden";
    settings_messages => "通知", "Notifications";
    notify_enable => "接收通知", "Receive notifications";
    notify_popup => "显示通知弹窗", "Show pop-ups";
    notify_privacy => "隐藏通知内容", "Hide notification content";
    notify_privacy_hint => "仅对弹窗生效，消息列表显示完整内容。", "Applies to pop-ups only. The message list shows full content.";
    notify_privacy_avatar => "模糊头像", "Blur avatar";
    notify_privacy_name => "模糊名称", "Blur name";
    notify_privacy_body => "替换正文", "Replace text";
    notify_private_body => "收到一条新消息", "New message";
    notify_suppress => "隐藏系统通知横幅", "Hide Windows banners";
    notify_suppress_hint => "将修改 Windows 通知设置，关闭后恢复。通知中心不受影响。", "Changes Windows notification settings. Turn off to restore. Notification Center isn't affected.";
    wechat_title => "微信", "WeChat";
    wechat_hint => "从本机微信数据库读取新消息，数据不上传。密钥从微信内存中读取，获取时需保持微信运行。", "Reads new messages from the local WeChat database. Nothing is uploaded. The key is read from WeChat memory, so keep WeChat running.";
    wechat_enable => "接收微信消息", "Receive WeChat messages";
    wechat_key_none => "未获取密钥", "No key";
    wechat_acquire => "获取密钥", "Acquire key";
    wechat_reacquire => "重新获取", "Reacquire";
    wechat_acquiring => "正在获取密钥…", "Acquiring key…";
    wechat_key_ok => "密钥已获取", "Key acquired";
    wechat_key_fail => "密钥获取失败，请打开微信后重试", "Couldn't acquire the key. Open WeChat and try again.";
    wechat_no_account => "未找到微信数据，请先登录微信", "No WeChat data found. Sign in to WeChat first.";
    settings_music => "音乐", "Music";
    settings_music_title => "播放器", "Players";
    settings_music_hint => "显示进度、歌词和封面，支持播放控制。需在播放器内加载组件。", "Progress, lyrics, cover art and playback controls. Loads a component inside the player.";
    music_netease_label => "网易云音乐", "NetEase CloudMusic";
    music_kugou_label => "酷狗音乐", "KuGou Music";
    settings_music_kugou_hint => "显示准确的进度和时长。需在酷狗安装目录加载组件。", "Accurate progress and duration. Loads a component in the KuGou folder.";
    music_qq_label => "QQ 音乐", "QQ Music";
    settings_music_qq_hint => "显示准确的进度，支持拖动。使用播放器自带接口，不修改文件。", "Accurate progress and seeking. Uses the built-in player interface and modifies no files.";
    bridge_status_not_detected => "未检测到播放器", "Player not detected";
    bridge_status_needs_restart => "需重启播放器", "Restart required";
    bridge_status_installed => "组件已安装", "Component installed";
    bridge_status_connecting => "连接中…", "Connecting…";
    bridge_status_connected => "已连接", "Connected";
    bridge_status_no_permission => "无目录写入权限", "Folder not writable";
    bridge_status_conflict => "与其他插件冲突", "Plugin conflict";
    bridge_status_unsupported => "不支持当前版本", "Version not supported";
    bridge_status_failed => "组件安装失败", "Installation failed";
    bridge_grant_hint => "需要管理员权限，授权后播放器将重启", "Requires admin permission. The player will restart.";
    bridge_grant => "授权", "Grant";
    bridge_granting => "等待授权…", "Waiting for permission…";
    bridge_grant_ok => "已授权，正在安装组件…", "Granted. Installing component…";
    bridge_grant_cancelled => "已取消授权", "Permission cancelled";
    bridge_grant_fail => "授权失败，请重试", "Couldn't get permission. Try again.";
    settings_diag => "高级", "Advanced";
    diag_clipboard_poll => "记录剪贴板", "Record clipboard";
    diag_music_poll => "显示播放信息", "Show playback info";
    diag_dev_overlay => "开发者模式", "Developer mode";
    diag_log_label => "日志", "Logs";
    diag_log_reveal => "打开文件夹", "Open folder";
    settings_reset_hint => "将清除所有设置、待办、闹钟、剪贴板记录、消息和微信密钥，清除后无法恢复。", "Clears all settings, tasks, alarms, clipboard history, messages and the WeChat key. This can't be undone.";
    settings_reset_label => "清除全部数据", "Clear all data";
    settings_reset_btn => "清除", "Clear";
    settings_reset_cancel => "取消", "Cancel";
    settings_reset_confirm => "清除并重启", "Clear and restart";
    time_just_now => "刚刚", "Just now";
    time_minutes_ago(n) => "{n} 分钟前", "{n} min ago";
    time_hours_ago(n) => "{n} 小时前", "{n} h ago";
    agents_empty => "暂无运行中的任务", "No running tasks";
    agents_done(name) => "{name} 已完成", "{name} completed";
    agents_stale(n) => "{n} 分钟无更新", "No updates for {n} min";
    agents_denied(n) => "已拦截 {n} 项操作", "Blocked actions: {n}";
    agents_dismiss => "关闭提醒", "Dismiss";
    agents_linked(name) => "{name} 已连接", "{name} connected";
    agents_added => "Agent 添加", "Added by agent";
    agents_did_add => "已添加", "Added";
    agents_did_edit => "已修改", "Edited";
    agents_did_done => "已完成", "Completed";
    agents_did_remove => "已删除", "Deleted";
    agents_todos(n) => "{n} 项待办", "{n} tasks";
    agents_alarms(n) => "{n} 个闹钟", "{n} alarms";
    agents_undo => "撤销", "Undo";
    agents_undone => "已撤销", "Undone";
    agents_undo_failed => "未能撤销", "Couldn't undo";
    agents_paste => "复制提示词到 Agent", "Copy prompt to agent";
    agents_copy => "复制", "Copy";
    agents_copy_prompt => "复制提示词", "Copy prompt";
    agents_recopy => "重新复制", "Copy again";
    agents_copied => "已复制", "Copied";
    agents_copy_failed => "复制失败", "Copy failed";
    agents_waiting => "等待 Agent 连接", "Waiting for agent";
    agents_more => "添加 Agent", "Add agent";
    agents_online => "已连接", "Connected";
    agents_offline => "未运行", "Not running";
    agents_remove => "从列表移除", "Remove from list";
    agents_clear => "清除", "Clear";
    agents_spent(time) => "已用 {time}", "{time} elapsed";
    agents_minutes(n) => "{n} 分钟", "{n} min";
    agents_hours(n) => "{n} 小时", "{n} h";
    access_title => "访问权限", "Access";
    access_tasks => "待办和日历", "Tasks, events";
    access_alarms => "闹钟", "Alarms";
    access_off => "关闭", "Off";
    access_read => "只读", "Read";
    access_write => "读写", "Edit";
    access_hint => "已开放的内容将发送给 Agent 使用的模型。", "Shared content is sent to your agent's model.";
    update_ready(version) => "新版本 {version} 已下载", "Version {version} downloaded";
    update_restart => "重启更新", "Restart";
    update_later => "稍后", "Later";
}

codes! {
    0 => "晴", "Clear";
    1 => "大部晴朗", "Mostly clear";
    2 => "少云", "Partly cloudy";
    3 => "阴", "Overcast";
    45 => "雾", "Fog";
    48 => "雾凇", "Rime fog";
    51 => "毛毛雨", "Drizzle";
    53 => "小雨", "Light rain";
    55 => "中雨", "Moderate rain";
    56 => "冻毛毛雨", "Freezing drizzle";
    57 => "冻毛毛雨", "Freezing drizzle";
    61 => "小雨", "Light rain";
    63 => "中雨", "Moderate rain";
    65 => "大雨", "Heavy rain";
    66 => "冻雨", "Freezing rain";
    67 => "强冻雨", "Heavy freezing rain";
    71 => "小雪", "Light snow";
    73 => "中雪", "Moderate snow";
    75 => "大雪", "Heavy snow";
    77 => "米雪", "Snow grains";
    80 => "小阵雨", "Light showers";
    81 => "阵雨", "Showers";
    82 => "强阵雨", "Heavy showers";
    85 => "阵雪", "Snow showers";
    86 => "强阵雪", "Heavy snow showers";
    95 => "雷暴", "Thunderstorm";
    96 => "雷暴伴冰雹", "Thunderstorm, hail";
    99 => "强雷暴伴冰雹", "Severe thunderstorm";
}

pub fn frame_pace(lang: Lang, frames: usize, worst: u128) -> String {
    match lang {
        Lang::Zh => format!("{frames} 帧/秒 最慢 {worst} 毫秒"),
        Lang::En => format!("{frames} FPS, worst {worst} ms"),
    }
}

/// 从周日起
pub fn weekdays(lang: Lang) -> [&'static str; 7] {
    match lang {
        Lang::Zh => ["日", "一", "二", "三", "四", "五", "六"],
        Lang::En => ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    }
}

#[cfg(all(test, feature = "headless"))]
mod tests {
    use gpui::prelude::*;
    use gpui::{canvas, div, FontWeight};

    use super::*;
    use crate::widgets::{rig::Rig, weighed_width};
    use crate::Look;

    #[test]
    fn weather_words_fit_the_left_column() {
        for lang in [Lang::Zh, Lang::En] {
            let look = Look { lang, light: false };
            let mut texts: Vec<_> = (0..100)
                .map(|code| (weather_code(lang, code).into(), FontWeight::SEMIBOLD))
                .collect();
            for by in [5, 8, 10, 20] {
                texts.push((weather_warmer(lang, by), FontWeight::MEDIUM));
                texts.push((weather_cooler(lang, by), FontWeight::MEDIUM));
            }
            Rig::new(
                look,
                1.0,
                (400.0, 100.0),
                |_, _| (),
                move |_, _, _| {
                    let texts = texts.clone();
                    div().child(canvas(
                        move |_, window, _| {
                            for (text, weight) in &texts {
                                let wide = weighed_width(text, *weight, window);
                                assert!(wide <= 136.0, "{text} {wide}");
                            }
                        },
                        |_, _, _, _| {},
                    ))
                },
            )
            .unwrap();
        }
    }
}
