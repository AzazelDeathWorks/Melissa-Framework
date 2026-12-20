# Melissa Studio · Düşük bellekli modeller ve alıntıya soru sorma

Standart belge araması model başlatmaz. Model kullanmak isterseniz dosyayı ve sunucuyu kendiniz seçersiniz. Bu geliştirme paketinde model, llama.cpp ve sanal makine yoktur. Aşağıdaki adımlar Linux x86-64 içindir.

## Önce küçük bir deneme yapın

1. **Ayarlar → Düşük bellekli yerel model** bölümünde **Sohbet ve alıntı** seçin. Örnek olarak `yerel-0.5b` adını, 8080 portunu ve 1.024 bağlamı kullanabilirsiniz. Adı seçmek sunucuda o modelin bulunduğunu kanıtlamaz. Güvendiğiniz GGUF dosyasını ve sunucu dağıtımını doğrulayın.
2. Tam dosya yollarını girerek komutu Studio klasöründe ayrı bir terminalde çalıştırın. Program yalnız yerel diskten yükler. Sunucunun çevrimdışı seçeneği bir işletim sistemi güvenlik duvarı sağlamaz. Hassas veriler için bağımsız ağ yalıtımı kullanın.
3. **Sağlayıcı formunu doldur** ile sohbet ayarlarını hazırlayın. Henüz kayıt yapılmaz. Sunucu adı, HTTP adresi, bağlam, giriş ve çıkış fiyatlarını denetleyin. Sıfır fiyatı yalnız ücretsiz yerel sunucuda kullanın. **API Kullanım Onayı** diğer sağlayıcılar için de geçerlidir. Model kullanmayı kabul ediyorsanız onay verin, ardından **Sağlayıcıyı Kaydet ve Seç** düğmesine basın. Fusion kapalı olmalıdır.
4. Bir proje açıp **Kaynak arşivi → Kaynak ekle** ile aşağıdaki üç satırı kaydedin. “sürüm kodu” aratın. Çıkan sonucun altından **Alıntıya sor** düğmesini seçin. Görünen satırı, modeli ve portu kontrol edin.
5. “Sürüm kodu nedir?” yazın. Yalnız bu soru için izin verip yerel modele sorun. Denemede model **MENEKŞE-482** bölümünü seçti. Kaynağı açtığınızda üçüncü satır görünür. İzin kutusu soru değiştiğinde sıfırlanır.
6. Sunucuyu kapatmak için komutun çalıştığı terminalde Ctrl+C kullanın. Studio penceresini kapatmak bağımsız model sürecini kapatmaz. Uyku sırasında port açık kalır.

```text
Yerel kurulum

Deneme projesinin sürüm kodu MENEKŞE-482 olarak belirlendi.
```

```sh
./melissa local-server --server "/tam/yol/llama-server" --model "/tam/yol/model.gguf" --alias yerel-0.5b --kind chat --port 8080 --context 1024 --idle-seconds 30
```

## Kaynak tüketimini yönetme

- Denenen sunucu [llama.cpp b13526](https://github.com/ggml-org/llama.cpp/releases/tag/b13526). Denenen metin modeli [Qwen2.5-Coder-0.5B-Instruct GGUF](https://huggingface.co/Qwen/Qwen2.5-Coder-0.5B-Instruct-GGUF) Q4_K_M. Farklı sürümler bayrakları desteklemeyebilir. Dosya özetleri kanıt paketinde yer alır. Model ve çalıştırılabilir dosyanın güvenilirliği kullanıcının sorumluluğundadır.
- `--context` için 512, 1024, 2048, 4096 veya 8192 verin. 512 yalnız kısa alıntılar için denenmiştir. Uzun sorular ve kod görevleri daha fazla alan ister. Yetersiz bağlamda işlem hata verir. Model ve sınır kendiliğinden değişmez.
- `--idle-seconds` 2–3600 arasındadır. Kısa bekleme belleği erken bırakır. Yeniden yükleme ilk yanıtı geciktirir. Hızlı ardışık sorularda daha uzun beklemeyi tercih edebilirsiniz. İki işlemci iş parçacığı, iki HTTP iş parçacığı ve tek paralel görev kullanılır. Boşta da kütüphane ve sunucu belleği kalır.
- `--kind qwen3` ve `--kind bge_m3` yalnız [anlam aramasına](STUDIO_SEMANTIC_TR.md) ayrılmış GGUF dosyaları içindir. Bu durumda arşivde aynı ad, model biçimi ve portu girin. Eşzamanlı iki sunucu için farklı port seçin. En az bellek için yalnız o anda gerekeni açın.
- Rust başlatıcısı Unix sistemlerinde yerini doğrudan sunucuya bırakır. Arka planda izleme veya yeniden başlatma servisi kurmaz. Başlatılan sunucuya Studio profili ve anahtar ortam değişkenleri aktarılmaz. Linux glibc bellek ayarları yalnız yeni sürece uygulanır. Studio ayarları değiştirilmez.
- Başlatıcı yalnız tam yol, normal dosya, `llama-server` adı, GGUF uzantısı ve dosya başlangıcını denetler. Bunlar yayıncı kimliğini veya dosyanın güvenilirliğini kanıtlamaz. Sunucu bu bilgisayardaki diğer süreçlerce de erişilebilen anahtarsız bir yerel portta çalışır. Çok kullanıcılı sistemde erişimi ayrıca sınırlayın.

## Alıntı ve izin sınırları

- Yalnız anahtarsız, açıkça sıfır fiyatlı ve `http://127.0.0.1:PORT/v1/chat/completions` adresindeki sohbet modeli kullanılabilir. Port aralığı 1024–65535. Sunucunun `/v1/models` yanıtında tam bir model ve beklenen isim bulunmalıdır. Yönlendirme, vekil sunucu, otomatik tekrar ve model değiştirme kapalıdır.
- Bir soru için tek kaynak parçası gönderilir. Sınır 320 karakterlik alıntı, 1.024 baytlık soru ve en çok 96 çıktı tokenıdır. Program sabit bir yönerge ekler. Başlık, komşu satırlar, başka belgeler, özel notlar, anahtarlar ve sohbet geçmişi bu isteğe eklenmez. İstem ve yanıt Studio tarafından arşivde saklanmaz.
- Rust katmanı proje kimliğini, kaynak özetini, UTF-8 bayt konumunu, satırı, alıntıyı ve model seçimini denetler. İzin ağ bağlantısından önce katalog sürümü ilerletilerek tek seferlik tüketilir. Hata veya iptalden sonra gerekirse **Yenile** ile eski izin yerine yeniden seçim yapın. Gönderilmiş veriler geri alınamaz. Yerel sunucu mevcut işlemi tamamlayabilir.
- Yalnız seçili metin içinde doğrulanan bölüm gösterilir. Boş, uydurulmuş veya eksik sayı içeren bazı çıktılar elenir. Modelin yanlış ama metinde bulunan bir sözü seçmesi mümkündür. Kaynağın doğruluğu, soruya uygunluk ve belgenin güncelliği ayrıca kontrol edilmelidir. Gömme modeli bulduğu metni sohbet modeline kendiliğinden iletmez.

## Terminal ve tekrar üretme

[Arşiv protokolünü](STUDIO_LIBRARY_TR.md) izleyin. `--json library --stdin --workspace PATH` komutuna güncel proje ve katalog sürümüyle `action=use` gönderin. İşlem olarak `kind=answer` ve bir `request` nesnesi kullanın. Bu nesne sonucun `id`, `digest`, `offset`, `line` ve `excerpt` alanlarını, liste yanıtındaki `answer_model.id` değerini `model_id` adıyla, ayrıca `question` ve `allow_once` alanlarını alır. Örnek istemci `tools/studio-tests/answer_model.py` dosyasıdır. Başarılı yanıtta yeni `revision`, doğrulanmış `citation`, token sayıları ve `answer` bulunur. Alıntı seçilemezse `answer` boştur.

Linux'ta yeni bir ağ ad alanı oluşturabilen bir hesap, Python 3.11+, iproute2, util-linux, strace, Node.js, Playwright ve Chromium kullanın. Sadece test süreçlerinin yerel geri döngü bağlantısı açık kalır. Kullanıcının ağ ayarlarına dokunulmaz. `MELISSA_BIN`, `LLAMA_SERVER`, `LOCAL_GGUF` ve `CHROMIUM` değişkenlerine tam yolları verin. Denenen dosyalar dışında boyut eşiklerini yeniden değerlendirin.

```sh
python3 -B tools/studio-tests/local_setup.py
python3 -B tools/studio-tests/answer_contract.py
STUDIO_ANSWER_PEAK_KIB=22528 sh tools/studio-tests/answer_offline.sh bench
STUDIO_ANSWER_CONTEXT=512 STUDIO_ANSWER_SLEEP=1 STUDIO_WAKE_CYCLES=8 STUDIO_MODEL_SLEEP_KIB=131072 sh tools/studio-tests/answer_offline.sh browser
STUDIO_ANSWER_CONTEXT=512 STUDIO_ANSWER_SLEEP=1 sh tools/studio-tests/answer_offline.sh trace
unshare --user --map-root-user --net sh -ec 'ip link set dev lo up && python3 -B tools/studio-tests/answer_quality.py'
```

Son deneme için kullanıcı tarafından seçilmiş 18 farklı Türkçe alıntı kullanılır. Bu sorular kodlama performansına ayrılmış sabit 12 görevden ayrıdır. Gömme için `EMBED_FORMAT` değerini `qwen3` veya `bge_m3`, `EMBED_GGUF` değerini ilgili dosyaya ayarlayıp aşağıdaki komutu her iki model için ayrı çalıştırın.

```sh
STUDIO_EMBED_SLEEP_KIB=184320 unshare --user --map-root-user --net sh -ec 'ip link set dev lo up && python3 -B tools/studio-tests/embedding_sleep.py'
```

Ek kontroller için kaynak deposu kökünde aşağıdaki komutları kullanın. `MELISSA_BIN` iyileştirilmiş Linux derlemesini göstermelidir. 16 ve 24 MiB sınırları, sırasıyla bu tek hizmetin ilk boşta ölçümüne ve 48 MiB görev hazırlığına aittir. Ayrı kod araması için 48 MiB ölçüm sınırı kullanılır.

```sh
python3 -B tools/studio-tests/local_server_contract.py
rustc +1.98.0 --edition=2024 -O tools/studio-tests/resources.rs -o target/studio-resources
STUDIO_MAX_IDLE_KIB=16384 STUDIO_MAX_TASK_KIB=24576 STUDIO_MAX_READ_CHARS=536870912 STUDIO_MAX_THREADS=4 STUDIO_MAX_IDLE_CPU_MS=25 target/studio-resources "$MELISSA_BIN"
STUDIO_SEARCH_ONLY=1 STUDIO_MAX_SEARCH_KIB=49152 target/studio-resources "$MELISSA_BIN"
```
