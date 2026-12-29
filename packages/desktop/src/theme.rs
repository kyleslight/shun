use gpui::{Rgba, WindowAppearance, rgb};
use serde_json::Value;
use std::cell::Cell;

// A GPUI window renders and paints on the UI thread. Read preferences once per frame.
thread_local! {
 static LIGHT:Cell<bool>=const{Cell::new(false)};
 static CHINESE:Cell<bool>=const{Cell::new(false)};
 static ACCENT:Cell<u32>=const{Cell::new(0x7899dc)};
}
pub fn apply(values: &Value, appearance: WindowAppearance) {
    LIGHT.set(match values["theme"].as_str() {
        Some("light") => true,
        Some("system") => matches!(
            appearance,
            WindowAppearance::Light | WindowAppearance::VibrantLight
        ),
        _ => false,
    });
    CHINESE.set(
        values["language"] == "zh-CN"
            || values["language"] == "system" && values["systemChinese"] == true,
    );
    let name = values["accent"].as_str().unwrap_or("blue");
    ACCENT.set({
        values["accentPalette"][name]
            .as_str()
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
            .unwrap_or(0x7899dc)
    });
}
pub fn tr(en: &'static str, zh: &'static str) -> &'static str {
    if CHINESE.get() { zh } else { en }
}
pub fn light() -> bool {
    LIGHT.get()
}
pub fn accent() -> u32 {
    ACCENT.get()
}
pub fn tinted(base: Rgba, amount: f32) -> Rgba {
    base.blend(Rgba {
        a: amount,
        ..rgb(accent())
    })
}
pub fn color(dark: u32) -> Rgba {
    if dark == 0x91a5ec {
        return rgb(accent());
    }
    if dark == 0x92b2ee {
        let a = rgb(accent());
        if light() { return tinted(rgb(0x102744), 0.45); }
        let b = color(0xeeeeee);
        return Rgba {
            r: a.r * 0.82 + b.r * 0.18,
            g: a.g * 0.82 + b.g * 0.18,
            b: a.b * 0.82 + b.b * 0.18,
            a: 1.,
        };
    }
    if !light() {
        return rgb(dark);
    }
    rgb(match dark {
        0x1b1b1b => 0xf1f1f1,
        0x141414 => 0xffffff,
        0x191919 => 0xf8f8f8,
        0x212121 => 0xfcfcfc,
        0x181818 | 0x121212 => 0xffffff,
        0x161616 => 0xfafafa,
        0x151515 | 0x1d1d1d | 0x1e1e1e | 0x202020 | 0x222222 => 0xf2f2f2,
        0x242424 | 0x2b2b2b | 0x282828 | 0x2a2a2a => 0xdddddd,
        0x262626 | 0x292929 => 0xe9e9e9,
        0x2c2c2c => 0xeaeaea,
        0x313131 => 0xeaeaea,
        0x303030 | 0x323232 | 0x333333 | 0x343434 | 0x353535 | 0x363636 | 0x383838 | 0x393939
        | 0x3d3d3d | 0x404040 | 0x444444 => 0xd0d0d0,
        0x6b6b6b | 0x6d6d6d | 0x737373 | 0x838383 => 0x8b8b8b,
        0x929292 | 0x999999 | 0x858585 => 0x6e6e6e,
        0xababab | 0xbbbbbb | 0xcbcbcb => 0x424242,
        0xc9c9c9 => 0x3f3f3f,
        0xaaaaaa => 0x505050,
        0xcccccc | 0xd0d0d0 => 0x404040,
        0xd5d5d5 => 0x283750,
        0xd7d7d7 => 0x373737,
        0xe6e6e6 | 0xe8e8e8 | 0xececec | 0xededed | 0xeeeeee | 0xefefef => 0x242424,
        0xe58085 => 0xb45d65,
        0x365784 => 0xc5d9fa,

        value => value,
    })
}

pub fn selection() -> Rgba {
    if light() {return Rgba{a:0.22,..rgb(accent())};}
    let mut c = rgb(accent());
    for v in [&mut c.r, &mut c.g, &mut c.b] {
        *v = *v * 0.68 + 0.32 * 36. / 255.;
    }
    c
}

// Resolve UI copy at render time so open views follow language changes.
pub fn label(text: &str) -> &str {
    if !CHINESE.get() {
        return text;
    }
    match text {
        "A workspace sets the working directory. Absolute paths use your account permissions." => {
            "工作区指定工作目录。绝对路径使用你的账户权限。"
        }
        "ARCHIVED TASKS" => "已归档任务",
        "Accent" => "强调色",
        "Active" => "运行中",
        "Skip" => "跳过",
        "Archived" => "已归档",
        "Base URL" => "接口地址",
        "Logs" => "日志",
        "done" => "已完成",
        "running" => "运行中",
        "error" => "出错",
        "cancelled" => "已取消",
        "Activity" => "活动",
        "Add provider" => "添加服务商",
        "Agent" => "智能体",
        "Agent Skills use the open SKILL.md format and load progressively only when relevant." => {
            "Agent Skill 使用开放的 SKILL.md 格式，并仅在相关时渐进加载。"
        }
        "Agent runtime" => "Agent 运行设置",
        "All" => "全部",
        "Always on" => "始终启用",
        "Appearance" => "外观",
        "Archive" => "归档",
        "Reply…" => "回复…",
        "Message Shun…" => "给 Shun 发消息…",
        "Ask Shun anything…" => "问问 Shun…",
        "Automatic context management" => "自动上下文管理",
        "Available" => "可用",
        "Balanced" => "均衡",
        "Breakdown" => "用量明细",
        "Cancel" => "取消",
        "Checking project…" => "正在检查项目…",
        "Choose a task" => "选择任务",
        "Choose project" => "选择项目",
        "Choose the deployment used by new requests and set its runtime behavior." => {
            "选择新请求使用的部署，并设置请求时行为。"
        }
        "Clear API key" => "清除 API 密钥",
        "Code" => "验证码",
        "Command/Ctrl + Enter always queues the message." => "⌘ / Ctrl + Enter 始终排队发送。",
        "Completed" => "已完成",
        "Computers" => "电脑",
        "Confirm delete" => "确认删除",
        "Confirm removal" => "确认移除",
        "Confirm unbind" => "确认解绑",
        "Connect phone" => "连接手机",
        "Context" => "上下文",
        "Context budget for each request" => "每次请求的上下文预算",
        "Conversation budget" => "对话可用",
        "Copy" => "复制",
        "Create" => "创建",
        "Create scheduled task" => "创建定时任务",
        "Creating a secure connection…" => "正在建立安全连接…",
        "Dark" => "深色",
        "Default deployment" => "默认部署",
        "Define connections and each model deployment's context and output limits." => {
            "配置服务商连接及模型部署的上下文与输出上限。"
        }
        "Delete" => "删除",
        "Delete project records" => "删除项目记录",
        "Delete this task?" => "删除此任务？",
        "Deliberate" => "审慎",
        "Deployment limits" => "部署上限",
        "Deployments" => "部署",
        "Devices" => "设备",
        "Direct local tool execution." => "直接执行本地工具。",
        "Disabled" => "已停用",
        "Discard replacement key" => "放弃替换密钥",
        "Edit" => "编辑",
        "Edit memory" => "编辑记忆",
        "Edit scheduled task" => "编辑定时任务",
        "Email" => "邮箱",
        "Enabled" => "已启用",
        "Environment" => "环境",
        "Everything you can add to Shun, and everything already here." => {
            "浏览可安装及已安装的插件。"
        }
        "Explicitly controls how quickly the agent moves from evidence to a small verified change." => {
            "显式控制 Agent 从证据进入小步修改与验证的速度。"
        }
        "Export current" => "导出当前任务",
        "Failed" => "失败",
        "Fast" => "快速",
        "Fetch models" => "获取模型",
        "Forget" => "忘记",
        "Generation behavior" => "生成行为",
        "High" => "高",
        "Import" => "导入",
        "Install" => "安装",
        "Installed" => "已安装",
        "Language" => "语言",
        "Language, interface theme, and one shared accent color." => "语言、界面主题与统一强调色。",
        "Light" => "浅色",
        "Loading…" => "加载中…",
        "Local" => "本机",
        "Low" => "低",
        "MODELS" => "模型",
        "Manage providers" => "管理服务商",
        "Max output" => "最大输出",
        "Medium" => "中",
        "Memory" => "记忆",
        "Mermaid diagrams switch with the interface." => "Mermaid 图表会随界面切换。",
        "Model" => "模型",
        "Model ID" => "模型 ID",
        "Model defaults" => "模型默认项",
        "Model window" => "模型窗口",
        "More consistent" => "更稳定",
        "More varied" => "更多变化",
        "Move messages and tool history. Uploaded file binaries stay on this device." => {
            "迁移消息与工具记录，上传的文件保留在本机。"
        }
        "Name" => "名称",
        "New project" => "新建项目",
        "New task" => "新建任务",
        "No matching scheduled tasks" => "没有匹配的定时任务",
        "No paired devices" => "暂无已配对设备",
        "No project" => "无项目",
        "No providers configured." => "尚未配置服务商。",
        "No scheduled tasks yet" => "暂无定时任务",
        "No tasks yet" => "暂无任务",
        "Not bound" => "未绑定",
        "Now" => "刚刚",
        "Off" => "已关闭",
        "Offline" => "离线",
        "On" => "已开启",
        "Output limit" => "输出上限",
        "PREFERENCES" => "偏好设置",
        "PUBLISHING" => "发布",
        "Pair a device" => "配对设备",
        "Paste API key" => "粘贴 API 密钥",
        "Paste new API key" => "粘贴新 API 密钥",
        "Pause" => "暂停",
        "Paused" => "已暂停",
        "Pending" => "等待中",
        "Phones" => "手机",
        "Plugins" => "插件",
        "Provider" => "服务商",
        "Provider connection" => "服务商连接",
        "Providers" => "服务商",
        "Providers & deployments" => "服务商与部署",
        "Providers define deployments; this page only chooses which one to use." => {
            "服务商负责定义部署，此处选择使用哪个部署。"
        }
        "Publisher identity" => "发布者身份",
        "Queue" => "排队",
        "RECENTS" => "最近",
        "Read-only here. Context and output limits are edited under Providers." => {
            "此处只读，上下文与输出上限在服务商中编辑。"
        }
        "Reasoning effort" => "思考强度",
        "Remote computers" => "远程电脑",
        "Remove" => "移除",
        "Remove this provider?" => "移除此服务商？",
        "Rename" => "重命名",
        "Rename task" => "重命名任务",
        "Restore" => "恢复",
        "Resume" => "恢复",
        "Run now" => "立即运行",
        "Running" => "运行中",
        "Save" => "保存",
        "Saving…" => "保存中…",
        "Scan with Shun Mobile, or paste this code into another Shun" => {
            "使用移动版扫码，或在另一台设备上粘贴此代码"
        }
        "Schedule" => "定时任务",
        "Schedule future work, set reminders, or monitor for updates." => {
            "安排任务、设置提醒或跟踪更新。"
        }
        "Search plugins" => "搜索插件",
        "Search projects" => "搜索项目",
        "Search scheduled tasks" => "搜索定时任务",
        "Search skills" => "搜索技能",
        "Search tasks" => "搜索任务",
        "Selected" => "已选中",
        "Send code" => "发送验证码",
        "Send during a reply" => "回复时发送消息",
        "Send now" => "立即发送",
        "Set up model" => "配置模型",
        "Settings" => "设置",
        "Shared by selection, progress, context, and diagrams." => {
            "统一用于选中、进度、上下文与图表。"
        }
        "Show more" => "显示更多",
        "Shun summarizes older turns before the conversation budget is exhausted." => {
            "Shun 会在对话空间用尽前总结较早内容。"
        }
        "Skills" => "技能",
        "Standalone task" => "独立任务",
        "Stop" => "停止",
        "System" => "跟随系统",
        "TASKS" => "任务",
        "Task output still follows the user." => "任务输出仍跟随用户语言。",
        "Task portability" => "任务迁移",
        "Temperature changes answer variation without changing the deployment." => {
            "Temperature 只改变回答的变化程度，不修改部署配置。"
        }
        "Terminal" => "终端",
        "Terminal unavailable." => "终端不可用。",
        "Test" => "测试",
        "Theme" => "主题",
        "Thinking" => "思考中",
        "Thinking depth for reasoning models. Applies to the next run." => {
            "推理模型的思考深度，在下一次运行时生效。"
        }
        "Tools run automatically" => "工具自动运行",
        "Unable to complete this action." => "无法完成此操作。",
        "Verify" => "验证",
        "Unbind" => "解绑",
        "Use" => "使用",
        "What should we build?" => "我们来做点什么？",
        "What's on your mind?" => "想聊点什么？",
        "Who plugins are published as. Verified once with an email code, then remembered on this computer." => {
            "使用邮箱验证码验证一次，本机会记住你的插件发布身份。"
        }
        "Working style" => "工作方式",
        "deployments" => "个部署",
        "total" => "总窗口",
        _ => text,
    }
}

pub fn chinese() -> bool {
    CHINESE.get()
}

pub fn mono() -> &'static str {
    if cfg!(windows) {
        "Consolas"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "monospace"
    }
}
