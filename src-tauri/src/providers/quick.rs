use super::*;
use std::process::ChildStdin;

// A one-use handoff. Only the worker owns the idle process. Dropping the
// sender on hide/mode change or reaching the deadline closes its Windows job.
pub(super) type Prepared = mpsc::Sender<mpsc::Sender<Result<Ready, &'static str>>>;

pub(super) struct Ready {
    pub cli: trust::Verified,
    pub session: Option<Session>,
}

impl Ready {
    fn start(stream: bool) -> Result<Self, &'static str> {
        let cli = find("codex")?;
        let session = if stream { Session::open(&cli) } else { None };
        Ok(Self { cli, session })
    }
}

#[derive(Default)]
pub struct Warm(Mutex<Option<Prepared>>);

impl Warm {
    pub(super) fn take(&self) -> Option<Prepared> {
        self.0.lock().unwrap().take()
    }
}

#[tauri::command]
pub fn prepare_codex(enabled: bool, stream: bool, state: tauri::State<Warm>) {
    *state.0.lock().unwrap() = enabled.then(|| prepare(stream));
}

fn prepare(stream: bool) -> Prepared {
    let (tx, rx): (Prepared, _) = mpsc::channel();
    thread::spawn(move || {
        let ready = Ready::start(stream);
        if let Ok(reply) = rx.recv_timeout(Duration::from_secs(60)) {
            let _ = reply.send(ready);
        }
    });
    tx
}

pub(super) struct Session {
    job: Option<Job>,
    child: std::process::Child,
    dir: tempfile::TempDir,
    input: ChildStdin,
    events: mpsc::Receiver<Value>,
    thread_id: String,
    default_effort: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Windows keeps the working directory locked until the process exits.
        drop(self.job.take());
        let _ = self.child.wait();
    }
}

pub(super) fn acquire(
    prepared: Option<Prepared>,
    stream: bool,
    cancel: &AtomicBool,
) -> Result<Ready, &'static str> {
    if cancel.load(Ordering::Acquire) {
        return Err("@error");
    }
    let (tx, rx) = mpsc::channel();
    if !prepared.is_some_and(|sender| sender.send(tx).is_ok()) {
        return Ready::start(stream);
    }
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err("@error");
        }
        match rx.recv_timeout(Duration::from_millis(60)) {
            Ok(ready) => return ready,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ready::start(stream),
            Err(_) => continue,
        }
    }
}

pub(super) fn connect(mut session: Session, model: &str, cancel: &AtomicBool) -> Option<Session> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let catalog = session.response(2, deadline, cancel)?;
    let entry = catalog["data"].as_array()?.iter().find(|m| {
        if model.is_empty() {
            m["isDefault"] == true
        } else {
            m["id"] == model || m["model"] == model
        }
    })?;
    let selected = entry["model"].as_str().or_else(|| entry["id"].as_str())?;
    session.default_effort = entry["defaultReasoningEffort"].as_str()?.to_owned();
    session.send(json!({"id":3,"method":"thread/start","params":{
        "model":selected,"modelProvider":"openai","serviceTier":"default",
        "cwd":session.dir.path(),"approvalPolicy":"never","sandbox":"read-only",
        "ephemeral":true,"environments":[],"isolatedDynamicTools":true,"dynamicTools":[],
        "baseInstructions":"You are a concise question-answering assistant. Answer in the language of the question.",
        "developerInstructions":"Do not use tools. Answer directly without progress updates.",
        "config":{"web_search":"disabled","model_reasoning_effort":session.default_effort}
    }})).ok()?;
    let result = session.response(3, deadline, cancel)?;
    session.thread_id = isolated_thread(&result, selected)?.to_owned();
    Some(session)
}

// Older servers may silently ignore experimental parameters. Fail closed
// before sending any user content and let the existing exec path handle it.
fn isolated_thread<'a>(result: &'a Value, model: &str) -> Option<&'a str> {
    if result["isolatedDynamicTools"] != true
        || result["thread"]["ephemeral"] != true
        || result["modelProvider"] != "openai"
        || result["model"] != model
        || result["sandbox"]["type"] != "readOnly"
        || result["sandbox"]["networkAccess"] != false
        || result["approvalPolicy"] != "never"
        || !result["instructionSources"].as_array()?.is_empty()
        || !matches!(result["serviceTier"].as_str(), None | Some("default"))
    {
        return None;
    }
    result["thread"]["id"].as_str().filter(|s| !s.is_empty())
}

impl Session {
    fn open(cli: &trust::Verified) -> Option<Self> {
        let dir = tempfile::tempdir().ok()?;
        let mut cmd = hidden(&cli.path);
        cmd.current_dir(dir.path())
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .args([
                "app-server",
                "--stdio",
                "-c",
                "web_search=\"disabled\"",
                "-c",
                "service_tier=\"default\"",
                "-c",
                "model_provider=\"openai\"",
            ]);
        for feature in [
            "shell_tool",
            "unified_exec",
            "hooks",
            "shell_snapshot",
            "apps",
            "plugins",
            "multi_agent_v2",
            "memories",
            "multi_agent",
        ] {
            cmd.args(["--disable", feature]);
        }
        let job = Job::new().ok()?;
        let mut child = job.spawn(&mut cmd).ok()?;
        let input = child.stdin.take()?;
        let stdout = child.stdout.take()?;
        let (tx, events) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let mut session = Self {
            job: Some(job),
            child,
            dir,
            input,
            events,
            thread_id: String::new(),
            default_effort: String::new(),
        };
        session.send(json!({"id":1,"method":"initialize","params":{
            "clientInfo":{"name":"pirilti","title":"Pirilti","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"experimentalApi":true}
        }})).ok()?;
        session.send(json!({"method":"initialized"})).ok()?;
        session
            .send(json!({"id":2,"method":"model/list","params":{}}))
            .ok()?;
        Some(session)
    }

    fn send(&mut self, message: Value) -> Result<(), String> {
        writeln!(self.input, "{message}").map_err(|_| "@error".into())
    }

    fn next(&self, deadline: Instant, cancel: &AtomicBool) -> Result<Value, String> {
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("@error".into());
            }
            if Instant::now() >= deadline {
                return Err("@timeout".into());
            }
            match self.events.recv_timeout(Duration::from_millis(60)) {
                Ok(v) => return Ok(v),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("@error".into()),
                Err(_) => continue,
            }
        }
    }

    fn response(&self, id: u32, deadline: Instant, cancel: &AtomicBool) -> Option<Value> {
        loop {
            let mut v = self.next(deadline, cancel).ok()?;
            if v.get("error").is_some() {
                return None;
            }
            if v["id"] == id {
                return v.get_mut("result").map(Value::take);
            }
        }
    }

    pub(super) fn answer(
        mut self,
        prompt: String,
        effort: Option<&str>,
        cancel: &AtomicBool,
        output: &Channel<Update>,
    ) -> Result<String, String> {
        if cancel.load(Ordering::Acquire) {
            return Err("@error".into());
        }
        self.send(json!({"id":4,"method":"turn/start","params":{
            "threadId":self.thread_id,"effort":effort.unwrap_or(&self.default_effort),
            "input":[{"type":"text","text":prompt}]
        }}))?;
        let deadline = Instant::now() + Duration::from_secs(180);
        let mut stream = Answer::default();
        let mut last = Instant::now() - Duration::from_secs(1);
        loop {
            let v = self.next(deadline, cancel)?;
            if v["id"] == 4 && v.get("error").is_some() {
                return Err(detail(&v["error"]));
            }
            if v["params"]["threadId"] != self.thread_id {
                continue;
            }
            if v["method"] == "turn/completed" {
                let turn = &v["params"]["turn"];
                if turn["status"] != "completed"
                    || !stream.complete
                    || stream.text.trim().is_empty()
                {
                    return Err(detail(&turn["error"]));
                }
                return Ok(stream.text.trim().into());
            }
            if stream.observe(&v)? && last.elapsed() >= Duration::from_millis(40) {
                let _ = output.send(Update::Answer(stream.text.clone()));
                last = Instant::now();
            }
        }
    }
}

fn detail(error: &Value) -> String {
    let msg = error["message"].as_str().unwrap_or_default();
    format!("@error {}", msg.chars().take(260).collect::<String>())
}

#[derive(Default)]
struct Answer {
    id: Option<String>,
    text: String,
    complete: bool,
}

impl Answer {
    fn observe(&mut self, v: &Value) -> Result<bool, String> {
        let p = &v["params"];
        let item = &p["item"];
        match v["method"].as_str() {
            Some("item/started" | "item/completed") if item["type"] == "webSearch" => {
                return Err("@webError".into())
            }
            Some("item/started")
                if item["type"] == "agentMessage" && item["phase"] == "final_answer" =>
            {
                self.id = item["id"].as_str().map(str::to_owned);
                self.text.clear();
                self.complete = false;
            }
            Some("item/agentMessage/delta")
                if self.id.as_deref().is_some_and(|id| p["itemId"] == id) =>
            {
                self.text.push_str(p["delta"].as_str().unwrap_or_default());
                return Ok(!self.text.is_empty());
            }
            Some("item/completed")
                if item["type"] == "agentMessage"
                    && (item["phase"] == "final_answer" || item["phase"].is_null()) =>
            {
                self.id = None;
                if matches!(
                    item["moderation"]["display"]["mode"].as_str(),
                    Some("hide" | "block")
                ) {
                    return Err("@error".into());
                }
                self.text = item["text"].as_str().unwrap_or_default().to_owned();
                self.complete = true;
                return Ok(true);
            }
            _ => {}
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_preparation_never_starts_a_turn() {
        let (tx, _rx): (Prepared, _) = mpsc::channel();
        assert!(acquire(Some(tx), true, &AtomicBool::new(true)).is_err());
    }

    #[test]
    fn requires_confirmed_isolation() {
        let ready = json!({
            "isolatedDynamicTools":true, "thread":{"id":"one", "ephemeral":true},
            "modelProvider":"openai","model":"test","sandbox":{"type":"readOnly","networkAccess":false},
            "approvalPolicy":"never","serviceTier":"default","instructionSources":[]
        });
        assert_eq!(isolated_thread(&ready, "test"), Some("one"));
        assert_eq!(isolated_thread(&ready, "other"), None);
        for field in [
            "isolatedDynamicTools",
            "thread",
            "sandbox",
            "instructionSources",
            "approvalPolicy",
        ] {
            let mut missing = ready.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(isolated_thread(&missing, "test").is_none());
        }
        let mut changed = ready;
        changed["serviceTier"] = json!("fast");
        assert!(isolated_thread(&changed, "test").is_none());
    }

    #[test]
    fn only_final_text_streams_and_completed_text_wins() {
        let mut a = Answer::default();
        let start = |phase| json!({"method":"item/started","params":{"item":{"type":"agentMessage","phase":phase,"id":"m"}}});
        let delta = |id, text| json!({"method":"item/agentMessage/delta","params":{"itemId":id,"delta":text}});
        a.observe(&start("commentary")).unwrap();
        assert!(!a.observe(&delta("m", "ignore")).unwrap());
        a.observe(&start("final_answer")).unwrap();
        assert!(!a.observe(&delta("other", "ignore")).unwrap());
        assert!(a.observe(&delta("m", "Pır")).unwrap());
        assert!(a.observe(&delta("m", "ıltı")).unwrap());
        assert_eq!(a.text, "Pırıltı");
        assert!(!a.complete);
        a.observe(&json!({"method":"item/completed","params":{"item":{"type":"agentMessage","id":"m","phase":"final_answer","text":"Pırıltı!"}}})).unwrap();
        assert!(a.complete);
        assert!(!a.observe(&delta("m", "late")).unwrap());
        assert_eq!(a.text, "Pırıltı!");
        assert!(a
            .observe(&json!({"method":"item/started","params":{"item":{"type":"webSearch"}}}))
            .is_err());
    }

    #[test]
    #[ignore = "requires signed Codex, no model turn"]
    fn local_setup() {
        let now = Instant::now();
        let flag = AtomicBool::new(false);
        let ready = acquire(Some(prepare(true)), true, &flag).unwrap();
        let session = connect(ready.session.unwrap(), "", &flag).expect("isolated session");
        println!(
            "Ready: {:?}, default effort: {}",
            now.elapsed(),
            session.default_effort
        );
        let dir = session.dir.path().to_owned();
        drop(session);
        assert!(!dir.exists());
    }

    #[test]
    #[ignore = "uses one Codex account turn"]
    fn local_latency() {
        let stream = env::var_os("PIRILTI_TEST_AUTO").is_none();
        let prepared = prepare(stream);
        thread::sleep(Duration::from_secs(3));
        let now = Instant::now();
        let (tx, rx) = mpsc::channel();
        let output = Channel::new(move |_| {
            let _ = tx.send(now.elapsed());
            Ok(())
        });
        let req = Request {
            provider: "codex".into(),
            search: if stream {
                SearchMode::Off
            } else {
                SearchMode::Auto
            },
            name: None,
            model: String::new(),
            effort: Some("low".into()),
            id: 1,
            images: vec![],
            prompt: "Gökkuşağı nasıl oluşur? Dört kısa cümleyle açıkla.".into(),
        };
        let answer = run(req, Arc::default(), output, Some(prepared)).unwrap();
        let updates: Vec<_> = rx.try_iter().collect();
        println!(
            "First: {:?}, total: {:?}, {} updates, {} chars",
            updates.first(),
            now.elapsed(),
            updates.len(),
            answer.chars().count()
        );
        assert!(!updates.is_empty());
        if stream {
            assert!(updates.len() > 1);
        }
    }
}
