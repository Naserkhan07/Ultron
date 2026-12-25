//! Ultron: a Rust rewrite of the QwenPaw server core.

mod agents;
mod api;
mod approvals;
mod brain;
mod briefing;
mod care;
mod chat;
mod context;
mod cron;
mod cron_api;
mod desktop;
mod draw;
mod eyes;
mod finder;
mod gate;
mod hindi;
mod hinglish;
mod instant;
mod mcp;
mod mcp_api;
mod media;
mod office;
mod office_app;
mod memory;
mod notices;
mod own;
mod phone;
mod planner;
mod routines;
mod watcher;
mod search;
mod skill_maker;
mod provider_api;
mod skill_api;
mod skills;
mod speech;
mod onevoice;
mod opener;
mod pilot;
mod providers;
mod research;
mod steps;
mod store;
mod thinking;
mod learned;
mod lineup;
mod offers;
mod toolbox;
mod tools;
mod takeover;
mod team;
mod vision;
mod screencheck;
mod web;
mod winctl;
mod wire;

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::Context;
use clap::Parser;

#[derive(Parser)]
#[command(version, about)]
struct Args {
    #[arg(long, default_value_t = 8088)]
    port: u16,
    /// Where this app keeps its own chats and settings.
    #[arg(long, env = "ULTRON_AGENT_DATA_DIR")]
    data_dir: Option<PathBuf>,
    /// QwenPaw folder to read agent files from (never written).
    #[arg(long, env = "QWENPAW_WORKING_DIR")]
    qwenpaw_dir: Option<PathBuf>,
    /// QwenPaw folder to read providers from (never written).
    #[arg(long, env = "QWENPAW_SECRET_DIR")]
    secret_dir: Option<PathBuf>,
    /// Folder the agent's tools work in. Defaults to <data-dir>/workspace.
    #[arg(long, env = "ULTRON_AGENT_WORKSPACE")]
    workspace: Option<PathBuf>,
    /// Built web console.
    #[arg(long, default_value = "console")]
    console_dir: PathBuf,
    /// The agent-desktop program. Without it the agent cannot see other apps.
    #[arg(long, default_value = "tools/agent-desktop.exe")]
    desktop_exe: PathBuf,
    /// Speech models: stt/ to listen, tts/ to speak.
    #[arg(long, default_value = "models")]
    speech_dir: PathBuf,
    /// List the configured providers and whether their keys can be read, then exit.
    #[arg(long)]
    check: bool,
}

pub struct App {
    pub providers: providers::Providers,
    pub store: Mutex<store::Store>,
    pub runs: chat::Runs,
    pub http: reqwest::Client,
    /// When each provider connection was last opened ahead of time.
    pub warmed: Mutex<std::collections::HashMap<String, std::time::Instant>>,
    pub tools: tools::Tools,
    pub approvals: approvals::Approvals,
    pub skills: skills::Skills,
    pub mcp: mcp::Mcp,
    pub cron: cron::Cron,
    pub desktop: desktop::Desktop,
    /// Where this program listens.
    pub port: u16,
    pub pilot: pilot::Pilot,
    pub vision: vision::Vision,
    pub board: draw::Board,
    pub toolbox: toolbox::Toolbox,
    pub thinking: thinking::Thinking,
    pub lineup: lineup::Lineup,
    pub media: media::Media,
    pub speech: Arc<speech::Speech>,
    pub notices: notices::Notices,
    pub routines: routines::Routines,
    pub learned: learned::Learned,
    pub offers: offers::Offers,
    pub watcher: watcher::Watcher,
    pub home: briefing::Home,
    pub phone: phone::Phone,
}

impl App {
    /// Open the connection to a model's provider before the user presses send,
    /// which saves the DNS and TLS setup on the first reply. No key or chat
    /// content is sent.
    pub fn warm(&self, slot: &providers::ModelSlot) {
        let Ok(endpoint) = self.providers.endpoint(&slot.provider_id) else { return };
        if !endpoint.url.starts_with("https://") {
            return;
        }
        let mut warmed = self.warmed.lock().unwrap();
        if warmed.get(&endpoint.url).is_some_and(|at| at.elapsed().as_secs() < 60) {
            return;
        }
        warmed.insert(endpoint.url.clone(), std::time::Instant::now());
        let request = self.http.head(&endpoint.url);
        tokio::spawn(async move {
            let _ = request.send().await;
        });
    }

    /// The agent's instruction files (the ones QwenPaw loads by default)
    /// plus where its tools run.
    /// Instructions for something spoken, short so that the answer comes soon.
    pub fn quick_prompt(&self) -> String {
        let note = |name: &str, most| std::fs::read_to_string(self.tools.agent_dir.join(name)).map(|t| context::clip(&t, most).to_string()).unwrap_or_default();
        // What the user told Ultron itself; the newest is at the end.
        let told = std::fs::read_to_string(self.tools.workspace.join("MEMORY.md")).unwrap_or_default();
        let told: Vec<&str> = told.lines().rev().take(25).collect();
        let told = match told.is_empty() {
            true => String::new(),
            false => format!("\nWhat the user told you to remember, newest first; keep to it:\n{}", context::clip(&told.join("\n"), 1_500)),
        };
        format!("{}\n\nToday is {}.\n{}\n{}{told}", agents::QUICK, chrono::Local::now().format("%A, %-d %B %Y, %-I:%M %p"), note("PROFILE.md", 600), note("MEMORY.md", 1_200))
    }

    pub fn system_prompt(&self) -> String {
        let mut parts: Vec<String> = ["AGENTS.md", "SOUL.md", "PROFILE.md"]
            .iter()
            .filter_map(|name| std::fs::read_to_string(self.tools.agent_dir.join(name)).ok())
            .collect();
        for dir in [&self.tools.agent_dir, &self.tools.workspace] {
            let path = dir.join("MEMORY.md");
            // Only real files: a link could point at something private.
            if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                let note = context::clip(&text, 8_000);
                parts.push(format!("Long-term memory from {}:\n{note}", path.display()));
            }
        }
        parts.extend(self.skills.prompt());
        parts.push(agents::prompt());
        if self.desktop.available() && self.toolbox.is_on(pilot::ACT) {
            parts.push(USES_THE_PC.into());
        }
        parts.push(format!(
            "Your working folder is {}. The operating system is {}. When the user states a lasting preference or \
             fact, save it with remember; search older notes with memory_search.",
            self.tools.workspace.display(),
            std::env::consts::OS,
        ));
        parts.join("\n\n")
    }
}

/// Without this, models claim that they have no mouse or no permission.
const USES_THE_PC: &str = "You can see and use this PC yourself. open starts apps and sites, look reads a window and numbers its \
    controls, act clicks them with the user's real mouse and types, see takes a picture of the screen, and live keeps watching while \
    you work. So when the user asks you to click, type or look at something, do it. Never say that you have no mouse, no tool or no \
    permission for the screen: the app itself asks the user when a yes is needed. If a step fails, look again and try once more, \
    then give the reason the tool gave. The one window you cannot operate is Ultron's own.";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    winctl::real_pixels();
    takeover::start();
    // A test locked to one window must never run with a build that ignores it.
    anyhow::ensure!(desktop::only().is_some() || std::env::var_os("ULTRON_ONLY").is_none(), "this build cannot be locked to one window");
    let args = Args::parse();
    let home = dirs::home_dir().context("no home folder")?;
    let data_dir = args.data_dir.unwrap_or_else(|| home.join(".ultron"));
    let qwenpaw = args.qwenpaw_dir.unwrap_or_else(|| home.join(".qwenpaw"));
    let secret = args.secret_dir.unwrap_or_else(|| {
        let mut name = qwenpaw.clone().into_os_string();
        name.push(".secret");
        name.into()
    });
    if args.check {
        providers::Providers::new(secret, &data_dir).report();
        return Ok(());
    }
    anyhow::ensure!(
        args.console_dir.join("index.html").is_file(),
        "web console not found in {}; pass --console-dir",
        args.console_dir.display()
    );
    std::fs::create_dir_all(&data_dir)?;
    anyhow::ensure!(
        std::fs::canonicalize(&data_dir).ok() != std::fs::canonicalize(&secret).ok(),
        "--data-dir must not be QwenPaw's secret folder"
    );
    let workspace = args.workspace.unwrap_or_else(|| data_dir.join("workspace"));
    std::fs::create_dir_all(&workspace)?;
    // Off limits even with approval. The workspace may sit inside the data
    // folder, so the data folder's files are listed one by one.
    let mut off_limits = vec![secret.clone()];
    off_limits.extend(["chats.json", "chats.tmp", "active_model.json", "providers", ".master_key", ".master_key.tmp", "skills.json", "mcp.json", "mcp.tmp", "cron.json", "cron.tmp", "tools.json", "phone.json", "phone.tmp", "routines.json", "routines.tmp", "learned.json", "learned.tmp", "offers.json", "thinking.json", "models.json", "icons.json", "browser"].map(|f| data_dir.join(f)));

    // A test locked to one window can ask the models that are connected already.
    let connected = desktop::only().and_then(|_| std::env::var_os("ULTRON_CONNECTED")).map(std::path::PathBuf::from);
    let agent_dir = qwenpaw.join("workspaces").join("default");
    let app = Arc::new(App {
        port: args.port,
        pilot: pilot::Pilot::new(data_dir.join("icons.json")),
        board: Default::default(),
        toolbox: toolbox::Toolbox::open(data_dir.join("tools.json")),
        thinking: thinking::Thinking::open(data_dir.join("thinking.json")),
        lineup: lineup::Lineup::open(data_dir.join("models.json")),
        providers: match &connected {
            Some(theirs) => providers::Providers::new(secret, theirs).read_only(),
            None => providers::Providers::new(secret, &data_dir),
        },
        store: Mutex::new(store::Store::open(data_dir.join("chats.json")).context("cannot read saved chats")?),
        runs: Default::default(),
        warmed: Default::default(),
        http: reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(20))
            .read_timeout(std::time::Duration::from_secs(300))
            .pool_idle_timeout(std::time::Duration::from_secs(600))
            .build()?,
        tools: tools::Tools { workspace: workspace.clone(), off_limits, agent_dir: agent_dir.clone() },
        approvals: Default::default(),
        speech: Arc::new(speech::Speech::new(args.speech_dir, data_dir.join("my-voice.wav"))),
        notices: Default::default(),
        routines: routines::Routines::open(data_dir.join("routines.json")),
        learned: learned::Learned::open(data_dir.join("learned.json")),
        offers: offers::Offers::open(data_dir.join("offers.json")),
        watcher: Default::default(),
        home: briefing::Home::open(data_dir.join("home.json")),
        phone: phone::Phone::open(data_dir.join("phone.json")),
        media: media::Media { dir: data_dir.join("media") },
        desktop: desktop::Desktop::new(args.desktop_exe),
        vision: vision::Vision::new(),
        mcp: mcp::Mcp::new(&agent_dir, &data_dir),
        cron: cron::Cron::open(&agent_dir, &data_dir).context("cannot read saved tasks")?,
        skills: skills::Skills::new(agent_dir.clone(), workspace.clone(), &data_dir),
    });

    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, args.port));
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .with_context(|| format!("cannot listen on {address}; is another copy running?"))?;
    println!("Ultron is running at http://{address}/");
    // Only once the port is ours, so a second copy cannot run tasks twice.
    cron::start(app.clone());
    phone::start(app.clone());
    app.speech.warm();
    tokio::spawn(lineup::keep_fresh(app.clone()));
    tokio::spawn(offers::keep_fresh(app.clone()));
    let warming = app.clone();
    tokio::spawn(async move { warming.pilot.opener.refresh().await });
    axum::serve(listener, api::router(app, &args.console_dir))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
