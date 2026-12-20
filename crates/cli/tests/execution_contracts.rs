use melissa_cli::{app::App, recipe::Recipe, settings::Settings};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
struct Fixture {
    temp: tempfile::TempDir,
    home: PathBuf,
    source: PathBuf,
    config: PathBuf,
    recipe: Recipe,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("state");
        let source = temp.path().join("project");
        let negative = temp.path().join("negative");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&negative).unwrap();
        for root in [&source, &negative] {
            fs::write(
                root.join("main.py"),
                b"import sys\nprint(int(sys.argv[1])-1)\n",
            )
            .unwrap();
        }
        fs::write(source.join("dirty.txt"), b"untouched user work\r\n").unwrap();
        let config = temp.path().join("config.json");
        fs::write(&config,serde_json::to_vec(&json!({"schema_version":"melissa.cli-settings/v1","provider_id":"operator-selected","endpoint":"https://provider.example.invalid/v1/responses","protocol":"open_ai_responses","model":"operator-model","credential":{"kind":"environment","name":"MELISSA_TEST_NONEXISTENT_KEY"},"context_tokens":1048576,"max_output_tokens":393216,"capabilities":{"tool_calling":true,"structured_output":false,"vision":false,"streaming":true},"json_object":true,"native_json_schema":false,"single_attempt":false,"rate_card":{"source":{"kind":"verified_host_rate_card","source_url":"https://provider.example.invalid/pricing","checked_at_unix_ms":1},"input_micro_usd_per_million":300000,"output_micro_usd_per_million":1200000,"cached_input_micro_usd_per_million":null,"cache_creation_micro_usd_per_million":null}})).unwrap()).unwrap();
        let recipe:Recipe=serde_json::from_value(json!({"schema_version":"melissa.cli-recipe/v1","agents":[{"profile":"melissa.code.implementer","goal":"Fix the program","write":true},{"profile":"melissa.code.reviewer","goal":"Inspect final source","write":false}],"writable_paths":["main.py"],"protected_paths":["dirty.txt"],"language":"python","entry":"main.py","negative_workspace":negative,"checks":[{"id":"one","input":1,"expected":1},{"id":"two","input":2,"expected":2}],"max_cost_micro_usd":5000000,"wall_time_ms":1800000})).unwrap();
        App::init(&home).unwrap();
        let app = App::open(&home).unwrap();
        app.configure(&config).unwrap();
        Self {
            temp,
            home,
            source,
            config,
            recipe,
        }
    }
    pub fn app(&self) -> App {
        App::open(&self.home).unwrap()
    }
    fn acceptance(&self, task: &Value) -> String {
        let id = task["task_id"].as_str().unwrap();
        let store = melissa_local_store::LocalStore::open(
            &self.home.join("tasks").join(id).join("store"),
            melissa_code_quality::vault::open_key(&self.home.join("store-key.dpapi")).unwrap(),
            Default::default(),
        )
        .unwrap();
        store
            .journal()
            .task(id)
            .unwrap()
            .contract
            .acceptance_contract_digest
    }
    pub fn task(&self) -> Value {
        self.app()
            .create_execution(
                &self.source,
                "Fix code and preserve dirty work",
                vec![],
                self.recipe.clone(),
            )
            .unwrap()
    }
}
#[test]
fn tokenizer_import_authenticates_before_publication_without_resolving_keys() {
    let f = Fixture::new();
    let legacy = f.app().configuration().unwrap()["settings_digest"].clone();
    let path = f.temp.path().join("tokenizer.json");
    let bytes = include_bytes!("../../model-gateway/tests/fixtures/local-tokenizer.json");
    fs::write(&path, bytes).unwrap();
    let mut settings: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    settings["local_tokenizer"] =
        json!({"path":path,"blake3":blake3::hash(bytes).to_hex().to_string()});
    fs::write(&f.config, serde_json::to_vec(&settings).unwrap()).unwrap();
    let imported = f.app().configure(&f.config).unwrap();
    assert_ne!(imported["settings_digest"], legacy);
    assert_eq!(imported["secret_resolved"], false);
    assert_eq!(
        imported["local_tokenizer"]["measurement"],
        "native_wire_only"
    );
    assert!(!imported.to_string().contains(path.to_str().unwrap()));
    let stored = fs::read(f.home.join("settings.enc")).unwrap();
    fs::write(&path, b"{}").unwrap();
    assert!(f.app().configure(&f.config).is_err());
    assert_eq!(fs::read(f.home.join("settings.enc")).unwrap(), stored);
    #[cfg(windows)]
    let denied = std::path::PathBuf::from(r"\\unreachable.invalid\share\tokenizer.json");
    #[cfg(unix)]
    let denied = {
        let link = f.temp.path().join("linked-tokenizer.json");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        link
    };
    settings["local_tokenizer"]["path"] = json!(denied);
    fs::write(&f.config, serde_json::to_vec(&settings).unwrap()).unwrap();
    assert!(matches!(
        f.app().configure(&f.config),
        Err(melissa_cli::Error::Denied(_))
    ));
    assert_eq!(fs::read(f.home.join("settings.enc")).unwrap(), stored);
}
#[test]
fn settings_import_and_display_never_resolve_or_disclose_the_credential_reference() {
    let f = Fixture::new();
    let v = f.app().configuration().unwrap();
    assert_eq!(v["secret_resolved"], false);
    assert!(!v.to_string().contains("MELISSA_TEST_NONEXISTENT_KEY"));
    assert!(
        !fs::read(f.home.join("settings.enc"))
            .unwrap()
            .windows(b"operator-model".len())
            .any(|w| w == b"operator-model")
    );
    let before = v["settings_digest"].clone();
    f.app().configure(&f.config).unwrap();
    assert_eq!(f.app().configuration().unwrap()["settings_digest"], before);
}
#[test]
fn recipe_plan_has_exact_write_scope_and_a_protected_oracle_without_model_answers() {
    let f = Fixture::new();
    let v = f.task();
    assert_eq!(v["state"], "awaiting_approval");
    let plan = f.app().progress(v["task_id"].as_str().unwrap()).unwrap();
    assert_eq!(
        plan["workflow"]["plan"]["nodes"].as_array().unwrap().len(),
        3
    );
    assert!(
        !plan["workflow"]["plan"]
            .to_string()
            .contains("\"expected\"")
    );
    assert_eq!(v["execution_plan"]["writable_paths"], json!(["main.py"]));
    assert_eq!(v["execution_plan"]["expected_answers_sent_to_model"], false);
    assert!(
        v["approval"]["meaning"]
            .as_str()
            .unwrap()
            .contains("paid model")
    );
}
#[tokio::test(flavor = "multi_thread")]
async fn unapproved_execution_cannot_resolve_a_key_or_start_a_model() {
    let f = Fixture::new();
    let v = f.task();
    let id = v["task_id"].as_str().unwrap();
    assert!(f.app().run_task(id, false).await.is_err());
    let current = f.app().show(id).unwrap();
    assert_eq!(current["state"], "awaiting_approval");
    assert_eq!(current["model_budget"]["known_cost_micro_usd"], 0);
    assert!(!f.home.join("tasks").join(id).join("control").exists());
}
#[test]
fn terminal_prepares_current_project_and_keeps_execution_separate_from_approval() {
    let f = Fixture::new();
    let recipe = f.temp.path().join("private acceptance.json");
    fs::write(&recipe, serde_json::to_vec(&f.recipe).unwrap()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_melissa"))
        .current_dir(&f.source)
        .arg("--home")
        .arg(&f.home)
        .arg("session")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "Fix main.py\n/create\n/run\n/approve\n/new Inspect main.py\n/acceptance \"{}\"\nFix main.py\n/create\n/run\n/approve\n/exit",
        recipe.display()
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let transcript = String::from_utf8(output.stdout).unwrap();
    assert!(transcript.contains("Melissa terminal oturumu"));
    assert!(transcript.contains(f.source.to_str().unwrap()));
    assert!(transcript.contains("Bu kayıt proje hazırlığıdır"));
    assert!(transcript.contains("Yürütme için kaynak bağlı onay"));
    assert!(transcript.contains("Onay kaydedildi"));
    assert!(!transcript.contains("\"expected\":"));
    let list = f.app().list().unwrap();
    let tasks = list["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let mut executable = 0;
    for task in tasks {
        assert_eq!(task["state"], "queued");
        let id = task["task_id"].as_str().unwrap();
        if f.app().show(id).unwrap()["execution_plan"].is_object() {
            executable += 1;
        }
        assert_eq!(
            f.app().metrics(id).unwrap()["metrics"]["model_dispatch_attempts"],
            0
        );
        assert!(!f.home.join("tasks").join(id).join("control").exists());
    }
    assert_eq!(executable, 1);
}
#[test]
fn changed_settings_or_source_invalidates_execution_approval() {
    let f = Fixture::new();
    let v = f.task();
    let id = v["task_id"].as_str().unwrap();
    let mut s: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    s["model"] = json!("different-model");
    fs::write(&f.config, serde_json::to_vec(&s).unwrap()).unwrap();
    f.app().configure(&f.config).unwrap();
    assert!(
        f.app()
            .approve(
                id,
                v["approval"]["request_id"].as_str().unwrap(),
                v["approval"]["digest"].as_str().unwrap()
            )
            .is_err()
    );
    assert_eq!(f.app().show(id).unwrap()["state"], "awaiting_approval");
}
#[test]
fn unsafe_or_ambiguous_recipe_and_inline_api_secrets_are_rejected() {
    let f = Fixture::new();
    let original = f.recipe;
    for path in [
        "../outside",
        "/",
        "C:/file",
        "AGENTS.md",
        "dirty.txt",
        "DIRTY.TXT",
    ] {
        let mut r = original.clone();
        r.writable_paths = std::collections::BTreeSet::from([path.into()]);
        assert!(r.validate().is_err(), "{path}");
    }
    let mut r = original.clone();
    r.checks[1].input = r.checks[0].input.clone();
    assert!(r.validate().is_err());
    let mut s: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    s["api_key"] = json!("DO_NOT_ACCEPT_INLINE_KEYS");
    assert!(serde_json::from_value::<Settings>(s).is_err());
}
#[test]
fn byte_diff_keeps_binary_and_crlf_and_delivery_cannot_be_invented() {
    let f = Fixture::new();
    let v = f.task();
    let id = v["task_id"].as_str().unwrap();
    let changed = b"binary\0\xff\r\n";
    fs::write(f.source.join("main.py"), changed).unwrap();
    let diff = f.app().diff_content(id).unwrap();
    assert_eq!(diff["changes"][0]["after_bytes"], json!(changed));
    assert!(
        f.app()
            .delivery(id, Some(&f.temp.path().join("fake-package")))
            .is_err()
    );
    assert!(!f.temp.path().join("fake-package").exists());
}
#[test]
fn runtime_bundle_contains_valid_profiles_and_skills_without_history_or_user_settings() {
    let c = melissa_cli::resources::catalog().unwrap();
    assert_eq!(c.profiles.len(), 18);
    assert_eq!(c.workers.len(), 3);
    assert_eq!(c.tools.tools.len(), 58);
    assert!(c.tools.tools.iter().any(|t| t.id == "extensions.use"));
    assert_eq!(c.modules.modules.len(), 2);
    for p in c.profiles.values() {
        assert!(matches!(
            p.module,
            melissa_core_contracts::Module::Core | melissa_core_contracts::Module::Code
        ));
        assert!(
            p.handoffs
                .iter()
                .all(|h| c.profiles.contains_key(&h.profile_id))
        );
    }
    for t in &c.tools.tools {
        assert!(matches!(
            t.owner_module,
            melissa_core_contracts::Module::Core | melissa_core_contracts::Module::Code
        ));
        assert!(t.referenced_by.iter().all(|p| c.profiles.contains_key(p)));
        assert!(
            t.worker_candidates
                .iter()
                .all(|w| c.workers.contains_key(w))
        );
    }
    for module in ["cyber", "game", "science", "fit", "repack"] {
        assert!(
            melissa_cli::resources::FILES
                .iter()
                .all(|(p, _)| !p.starts_with(&format!("catalog/agents/{module}/")))
        );
    }
    assert!(c.backlog.items.is_empty());
    assert!(
        melissa_cli::resources::FILES
            .iter()
            .all(|(p, _)| !p.starts_with("reports/")
                && !p.contains("settings")
                && !p.contains("backlog"))
    );
    let tools = c.profiles["melissa.code.implementer"]
        .tool_ids
        .iter()
        .cloned()
        .collect();
    let capabilities = c.profiles["melissa.code.implementer"]
        .authority
        .capability_ceiling
        .iter()
        .cloned()
        .collect();
    let (pins, registry, policy) =
        melissa_cli::resources::skills("melissa.code.implementer", tools, capabilities).unwrap();
    let material = registry
        .load(&pins[0], &policy)
        .unwrap()
        .material()
        .unwrap();
    assert!(material.files.contains_key("SKILL.md"));
    assert!(!material.files.keys().any(|p| p.starts_with("evals/")));
}
#[test]
fn private_recipe_and_key_reference_inside_project_are_refused_before_inference() {
    let f = Fixture::new();
    let private = f.source.join("private-recipe.json");
    fs::write(&private, serde_json::to_vec(&f.recipe).unwrap()).unwrap();
    let result = f.app().create_execution(
        &f.source,
        "must refuse private recipe",
        vec![],
        Recipe::read(&private).unwrap(),
    );
    assert!(matches!(result, Err(melissa_cli::Error::Denied(_))));
    let mut settings: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    settings["credential"] = json!({"kind":"file","path":f.source.join("key-never-read.txt")});
    fs::write(&f.config, serde_json::to_vec(&settings).unwrap()).unwrap();
    f.app().configure(&f.config).unwrap();
    assert!(!f.source.join("key-never-read.txt").exists());
    assert!(matches!(
        f.app().create_execution(
            &f.source,
            "must refuse in-source key reference",
            vec![],
            f.recipe.clone()
        ),
        Err(melissa_cli::Error::Denied(_))
    ));
    assert_eq!(fs::read_dir(f.home.join("tasks")).unwrap().count(), 0);
}
#[test]
fn forward_slash_external_file_reference_does_not_read_a_key_during_task_creation() {
    let f = Fixture::new();
    let mut settings: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    let private = f.temp.path().join("external-key-not-created.txt");
    settings["credential"] =
        json!({"kind":"file","path":private.to_string_lossy().replace('\\',"/")});
    fs::write(&f.config, serde_json::to_vec(&settings).unwrap()).unwrap();
    f.app().configure(&f.config).unwrap();
    let recipe_path = f.temp.path().join("outside-recipe.json");
    fs::write(&recipe_path, serde_json::to_vec(&f.recipe).unwrap()).unwrap();
    let recipe = Recipe::read(&PathBuf::from(
        recipe_path.to_string_lossy().replace('\\', "/"),
    ))
    .unwrap();
    let task = f
        .app()
        .create_execution(
            &f.source,
            "create only; never read missing credential",
            vec![],
            recipe,
        )
        .unwrap();
    assert_eq!(task["state"], "awaiting_approval");
    assert_eq!(task["model_budget"]["known_cost_micro_usd"], 0);
    assert!(!private.exists());
}

#[test]
fn new_executable_tasks_approve_serial_verification_even_from_a_single_step_recipe() {
    let mut f = Fixture::new();
    f.recipe.agents.truncate(1);
    let v = f.task();
    let profiles = v["profile"].as_array().unwrap();
    assert!(profiles.iter().any(|p| p == "melissa.code.implementer"));
    assert!(profiles.iter().any(|p| p == "melissa.code.test-engineer"));
    assert!(profiles.iter().any(|p| p == "melissa.code.reviewer"));
    assert_eq!(v["state"], "awaiting_approval");
    assert_eq!(v["model_budget"]["active_requests"], 0);
    assert_eq!(v["model_budget"]["known_cost_micro_usd"], 0);
}

#[test]
fn read_only_recipe_does_not_add_model_rounds_and_keeps_host_acceptance() {
    let mut f = Fixture::new();
    f.recipe.agents = vec![f.recipe.agents[1].clone()];
    let before = f.recipe.acceptance_digest().unwrap();
    let task = f.task();
    let agents = task["execution_plan"]["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["profile"], "melissa.code.reviewer");
    assert!(
        task["profile"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "melissa.core.independent-qa")
    );
    assert_eq!(f.acceptance(&task), before);
    assert_eq!(task["task_accepted"], false);
}

#[test]
fn agent_strategy_lab_control_is_one_writer_with_the_same_protected_host_acceptance() {
    let f = Fixture::new();
    let before = f.recipe.acceptance_digest().unwrap();
    let mut settings: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    settings["lab_variant"] = json!("agent_strategy_off");
    fs::write(&f.config, serde_json::to_vec(&settings).unwrap()).unwrap();
    f.app().configure(&f.config).unwrap();
    let task = f.task();
    assert_eq!(
        task["execution_plan"]["agents"].as_array().unwrap().len(),
        1
    );
    assert_eq!(f.acceptance(&task), before);
    assert!(
        task["profile"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "melissa.core.independent-qa")
    );
    assert_eq!(task["model_budget"]["known_cost_micro_usd"], 0);
}

#[test]
fn model_inventory_requires_explicit_fusion_before_granting_access() {
    let f = Fixture::new();
    let mut config: Value = serde_json::from_slice(&fs::read(&f.config).unwrap()).unwrap();
    let mut alternate = config.clone();
    alternate["provider_id"] = json!("alternative-fixture");
    alternate["endpoint"] = json!("https://alternate.example.invalid/v1/responses");
    alternate["model"] = json!("alternate-model");
    alternate["credential"] =
        json!({"kind":"environment","name":"MELISSA_UNUSED_POOL_FIXTURE_KEY"});
    alternate["tool_profile"] = json!("terminal");
    config["model_pool"] = json!([{"id":"alternate","settings":alternate}]);
    fs::write(&f.config, serde_json::to_vec(&config).unwrap()).unwrap();
    let imported = f.app().configure(&f.config).unwrap();
    assert_eq!(imported["secret_resolved"], false);
    assert_eq!(imported["models"].as_array().unwrap().len(), 2);
    let task = f.task();
    let normal = &task["execution_plan"]["approved_models"];
    assert_eq!(normal.as_array().unwrap().len(), 1);
    assert_eq!(normal[0]["role"], "selected");
    assert!(!task.to_string().contains("alternative-fixture"));
    assert_eq!(imported["models"][1]["role"], "inactive");
    let normal_digest = task["settings_digest"].clone();
    config["fusion_worker"] = json!("nonexistent");
    fs::write(&f.config, serde_json::to_vec(&config).unwrap()).unwrap();
    assert!(f.app().configure(&f.config).is_err());
    assert_eq!(
        f.app().configuration().unwrap()["settings_digest"],
        normal_digest
    );
    config["fusion_worker"] = json!("alternate");
    fs::write(&f.config, serde_json::to_vec(&config).unwrap()).unwrap();
    let change = f.app().configure(&f.config).unwrap();
    assert_ne!(change["settings_digest"], normal_digest);
    let task = f.task();
    let plan = &task["execution_plan"]["approved_models"];
    assert_eq!(plan[0]["role"], "planner_reviewer");
    assert_eq!(plan[1]["role"], "worker");
    assert_eq!(plan[1]["tool_profile"], "terminal");
    assert_eq!(plan[1]["provider"], "alternative-fixture");
    assert!(!task.to_string().contains("MELISSA_UNUSED_POOL_FIXTURE_KEY"));
    assert_eq!(task["model_budget"]["active_requests"], 0);
    let approved_digest = task["settings_digest"].clone();
    config["model_pool"][0]["settings"]["tool_profile"] = json!("hybrid");
    fs::write(&f.config, serde_json::to_vec(&config).unwrap()).unwrap();
    let changed = f.app().configure(&f.config).unwrap();
    assert_ne!(changed["settings_digest"], approved_digest);
}
