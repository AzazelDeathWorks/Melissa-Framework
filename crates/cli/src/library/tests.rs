use super::*;
struct Test {
    _dir: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
    cache: Arc<Mutex<Cache>>,
}
impl Test {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let home = base.join("state");
        let root = base.join("project");
        fs::create_dir(&root).unwrap();
        App::init(&home).unwrap();
        Self {
            _dir: tmp,
            home,
            root,
            cache: Default::default(),
        }
    }
    async fn request(&self, req: Request) -> Result<Value> {
        handle(
            self.home.clone(),
            self.root.clone(),
            self.cache.clone(),
            req,
        )
        .await
    }
    async fn list(&self) -> Value {
        self.request(Request::List {}).await.unwrap()
    }
    async fn change(&self, v: &Value, op: Value) -> Result<Value> {
        self.request(parse(&bytes(
            &json!({"action":"use","project":v["project"],"revision":v["revision"],"operation":op}),
        )?)?)
        .await
    }
    async fn search(&self, v: &Value, q: &str) -> Value {
        self.change(v, json!({"kind":"search","query":q}))
            .await
            .unwrap()
    }
}
fn import(text: &str) -> Value {
    json!({"kind":"import","title":"Yerel notlar","version":"v1.2.3","html":false,"text":text})
}
fn open(hit: &Value) -> Value {
    json!({"kind":"open","id":hit["id"],"digest":hit["digest"],"offset":hit["offset"]})
}

#[tokio::test]
async fn tr_en_versions_offsets_reopen_and_forget() {
    let f = Test::new();
    let v = f
        .change(
            &f.list().await,
            import("IĞDIR için İZİN\nkanal kodu E0037\n\nData backup procedure"),
        )
        .await
        .unwrap();
    let v1 = f.search(&v, "izin Iğdır").await;
    assert_eq!(v1["cold"], true);
    assert_eq!(v1["hits"][0]["line"], 1);
    let v2 = f.search(&v, "E0037 v1.2.3").await;
    assert_eq!(v2["cold"], false);
    let hit = &v2["hits"][0];
    assert_eq!(hit["line"], 2);
    assert_eq!(hit["excerpt"], "kanal kodu E0037");
    let detail = f.change(&v, open(hit)).await.unwrap();
    assert!(detail["text"].as_str().unwrap().starts_with("kanal kodu"));
    assert_eq!(f.search(&v, "v1-2-3").await["hits"], json!([]));
    assert_eq!(f.search(&v, "E0037 v1.2.4").await["hits"], json!([]));
    let english = f.search(&v, "yedekleme").await;
    assert_eq!(english["hits"][0]["line"], 4);
    assert_eq!(english["hits"][0]["direct"], false);
    assert_eq!(english["network_calls"], 0);
    f.cache.lock().unwrap().clear();
    assert_eq!(f.search(&v, "backup").await["cold"], true);
    let deleted = f
        .change(&v, json!({"kind":"remove","id":hit["id"]}))
        .await
        .unwrap();
    assert_eq!(deleted["sources"], json!([]));
    assert!(f.change(&deleted, open(hit)).await.is_err());
    assert!(f.change(&v, open(hit)).await.is_err());
    assert_eq!(f.search(&deleted, "backup").await["hits"], json!([]));
    let app = App::open(&f.home).unwrap();
    let a = Archive::new(&app, &f.root).unwrap();
    assert!(!a.body_path(hit["id"].as_str().unwrap()).unwrap().exists());
}

#[tokio::test]
async fn html_is_plain_text_and_never_grants_tools() {
    let f = Test::new();
    let mut body = import(
        "<html><head><title>Hidden</title><style>a {}</style></head><body><nav>skip</nav><script>fetch('hidden')</script><h1>Arşiv</h1><p>R&amp;D <b>raporu</b> 🙂</p><p>&lt;script&gt; should stay inert</p></body></html>",
    );
    body["html"] = json!(true);
    body["url"] = json!("https://example.org/guide.html");
    let v = f.change(&f.list().await, body).await.unwrap();
    assert_eq!(f.search(&v, "hidden").await["hits"], json!([]));
    let results = f.search(&v, "raporu").await;
    assert_eq!(results["hits"][0]["excerpt"], "R&D raporu 🙂");
    let detail = f.change(&v, open(&results["hits"][0])).await.unwrap();
    assert!(
        detail["text"]
            .as_str()
            .unwrap()
            .contains("<script> should stay inert")
    );
    assert_eq!(results["hits"][0]["url"], "https://example.org/guide.html");
}
#[tokio::test]
async fn duplicate_ignored_distinct_versions_allowed_and_replacement_invalidates_old_links() {
    let f = Test::new();
    let v = f
        .change(&f.list().await, import("calendar anchor"))
        .await
        .unwrap();
    let hit = f.search(&v, "calendar").await["hits"][0].clone();
    assert!(f.change(&v, import("calendar anchor")).await.is_err());
    let mut update = import("calendar anchor");
    update["version"] = json!("v2.0.0");
    let v = f.change(&v, update).await.unwrap();
    assert_eq!(
        f.search(&v, "calendar").await["hits"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let mut replace = import("changed");
    replace["replace"] = hit["id"].clone();
    let next = f.change(&v, replace.clone()).await.unwrap();
    assert!(f.change(&v, replace).await.is_err());
    assert!(f.change(&next, open(&hit)).await.is_err());
    assert_eq!(f.search(&next, "calendar v1.2.3").await["hits"], json!([]));
    assert_eq!(
        f.search(&next, "changed").await["hits"][0]["excerpt"],
        "changed"
    );
}

#[tokio::test]
async fn warmed_cache_never_serves_corrupted_or_missing_content() {
    let f = Test::new();
    let text = "GizliTakvimNotu";
    let v = f.change(&f.list().await, import(text)).await.unwrap();
    let hit = f.search(&v, text).await["hits"][0].clone();
    let app = App::open(&f.home).unwrap();
    let a = Archive::new(&app, &f.root).unwrap();
    let path = a.body_path(hit["id"].as_str().unwrap()).unwrap();
    let catalog = a.directory.join("catalog.enc");
    drop(a);
    let mut raw = fs::read(&path).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains(text));
    assert!(!String::from_utf8_lossy(&fs::read(&catalog).unwrap()).contains("Yerel notlar"));
    let last = raw.len() - 1;
    raw[last] ^= 1;
    fs::write(&path, raw).unwrap();
    assert!(
        f.change(&v, json!({"kind":"search","query":text}))
            .await
            .is_err()
    );
    assert!(f.change(&v, open(&hit)).await.is_err());
    fs::rename(catalog, path.with_extension("save")).unwrap();
    assert!(f.request(Request::List {}).await.is_err());
    assert!(path.exists());
}

#[tokio::test]
async fn different_project_cannot_receive_archive_titles_queries_or_results() {
    let f = Test::new();
    let v = f
        .change(&f.list().await, import("FirstProjectOnly"))
        .await
        .unwrap();
    let hit = f.search(&v, "FirstProjectOnly").await["hits"][0].clone();
    fs::rename(&f.root, f.root.with_extension("first")).unwrap();
    fs::create_dir(&f.root).unwrap();
    let other = f.list().await;
    assert_ne!(other["project"], v["project"]);
    assert_eq!(other["sources"], json!([]));
    assert!(f.change(&v, open(&hit)).await.is_err());
    assert!(f.change(&other, open(&hit)).await.is_err());
    assert_eq!(
        f.search(&other, "FirstProjectOnly").await["hits"],
        json!([])
    );
}
#[tokio::test]
async fn network_requires_explicit_consent_fixed_destinations_and_current_revision() {
    let f = Test::new();
    let v = f.list().await;
    let url = "https://doc.rust-lang.org/book/ch01-01-installation.html";
    let mut op = json!({"kind":"fetch","title":"Kitap","version":"","url":url,"allow_once":false});
    assert!(matches!(
        f.change(&v, op.clone()).await,
        Err(Error::Denied(_))
    ));
    op["allow_once"] = json!(true);
    for candidate in [
        "https://127.0.0.1/a",
        "file:///etc/hosts",
        "https://doc.rust-lang.org.example.org/book/x.html",
        "https://doc.rust-lang.org/book/x.html?q=term",
        "https://user@doc.rust-lang.org/book/x.html",
        "https://doc.rust-lang.org/book/%2fpath.html",
        "http://doc.rust-lang.org/book/x.html",
    ] {
        op["url"] = json!(candidate);
        assert!(matches!(
            f.change(&v, op.clone()).await,
            Err(Error::Denied(_))
        ));
    }
    assert_eq!(v, f.list().await);
    op["url"] = json!(url);
    let _ = f.change(&v, import("notlar")).await.unwrap();
    assert!(matches!(f.change(&v, op).await, Err(Error::Conflict(_))));
}

#[tokio::test]
async fn quote_preserves_the_original_utf8_offset_and_expanded_match() {
    let f = Test::new();
    let text = format!("Başlık\r\n  {} backup doğrulama\n", "İğdır 🙂 ".repeat(85));
    let v = f.change(&f.list().await, import(&text)).await.unwrap();
    let hits = f.search(&v, "yedekleme").await;
    let h = &hits["hits"][0];
    assert_eq!(h["line"], 2);
    let quote = h["excerpt"].as_str().unwrap();
    assert!(quote.contains("backup"));
    let proof = f.change(&v, open(h)).await.unwrap();
    assert_eq!(proof["line"], 2);
    assert!(proof["text"].as_str().unwrap().starts_with(quote));
    let mut invalid = open(h);
    invalid["offset"] = json!(text.find('İ').unwrap() + 1);
    assert!(f.change(&v, invalid).await.is_err());
}

#[tokio::test]
async fn unused_index_expires_even_if_the_browser_never_closes_the_dialog() {
    let f = Test::new();
    let v = f.change(&f.list().await, import("İşlem")).await.unwrap();
    let cache = f.cache.clone();
    {
        let app = App::open(&f.home).unwrap();
        let mut guard = cache.lock().unwrap();
        let archive = Archive::new(&app, &f.root).unwrap();
        let catalog = archive.load().unwrap();
        assert_eq!(
            guard.search(&archive, &catalog, "işlem").unwrap()["cold"],
            true
        );
        guard.arm(&cache, std::time::Duration::from_millis(20));
        guard.arm(&cache, std::time::Duration::from_millis(20));
    }
    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
    assert_eq!(f.search(&v, "işlem").await["cold"], true);
    assert_eq!(f.search(&v, "işlem").await["cold"], false);
}

#[tokio::test]
async fn version_metadata_beats_cross_references_and_specific_tools_remain_specific() {
    let f = Test::new();
    let v=f.change(&f.list().await,import("Use the local documentation to open a manual.\n\nLinux uses Clang. Older v1.2.1 releases differ.")).await.unwrap();
    assert_eq!(f.search(&v, "1.2.3 Linux").await["hits"][0]["line"], 3);
    assert_eq!(f.search(&v, "v1.2.1 Linux").await["hits"], json!([]));
    assert_eq!(f.search(&v, "Linux derleyici").await["hits"][0]["line"], 3);
    assert_eq!(f.search(&v, "Linux GCC").await["hits"], json!([]));
    assert_eq!(
        f.search(&v, "yerel belge nasıl açılır").await["hits"][0]["line"],
        1
    );
}

#[tokio::test]
async fn a_four_part_address_is_not_a_release_constraint() {
    let f = Test::new();
    let v = f
        .change(&f.list().await, import("Local service at 127.0.0.1"))
        .await
        .unwrap();
    assert_eq!(f.search(&v, "127.0.0.1").await["hits"][0]["line"], 1);
}

#[tokio::test]
async fn turkish_number_variants_preserve_exact_identifiers_and_line_locations() {
    let f = Test::new();
    let v=f.change(&f.list().await,import("Tanıtım\nÜrünler kraft kâğıda sarılır.\n\nKaynak hazır.\n\nE0037ler\n\nSatırlar doğrulandı.\n\nÜrün hazır.")).await.unwrap();
    let hits = f.search(&v, "ürün").await;
    assert_eq!(hits["hits"][0]["line"], 10);
    assert_eq!(hits["hits"][0]["direct"], true);
    assert_eq!(hits["hits"][1]["line"], 2);
    assert_eq!(hits["hits"][1]["direct"], false);
    let reopened = f.change(&v, open(&hits["hits"][1])).await.unwrap();
    assert_eq!(reopened["line"], 2);
    assert!(reopened["text"].as_str().unwrap().starts_with("Ürünler"));
    assert_eq!(f.search(&v, "kaynaklar").await["hits"][0]["line"], 4);
    assert_eq!(f.search(&v, "satır").await["hits"][0]["line"], 8);
    assert_eq!(f.search(&v, "E0037").await["hits"], json!([]));
    assert_eq!(f.search(&v, "v1.2.3ler").await["hits"], json!([]));
}
