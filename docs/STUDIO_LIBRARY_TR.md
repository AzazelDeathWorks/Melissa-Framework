# Melissa Studio · Kaynak arşivi

## İlk sorgu

1. Bir proje açın. Sol menüde **Kaynak arşivi → Kaynak ekle → Dosya veya metin** yolunu izleyin.
2. UTF-8 kodlu bir metin, Markdown, reStructuredText veya HTML dosyası seçin. Metni elle de yapıştırabilirsiniz. Bir başlık ve varsa sürüm ekleyin. HTML ayıklamayı yalnız HTML girdisi için seçin.
3. **Arşive ekle** ile proje için ayrı bir şifreli kopya kaydedin. Kaynak dosyada daha sonra yapılan düzenlemeler kendiliğinden aktarılmaz.
4. Bir sözcük, dosya adı, hata kodu veya sürüm arayın. Örneğin “Aralık ayında yedekleme başlar.” satırını bulmak için `backup` yazın. **Proje dosyalarında da ara** ile o sorguda açık proje dosyalarını da tarayabilirsiniz. Kod ve belge sonuçları ayrı başlıklarla görünür.
5. Bir alıntıyı açın. Kaydedilen kopyanın satırı, başlığı, gözlem zamanı, sürümü, varsa adresi ve BLAKE3 içerik özeti denetlenebilir. Satır numarası HTML'den ayıklanmış metne aittir. **Devamını oku** bir sonraki bölümü getirir.
6. Sol listeden kaynağı seçin. **Kopyayı değiştir** yeni bir yerel metin alır. **Arşivden sil** kayıtlı kopyayı onayla kaldırır. Özgün dosyaya dokunmaz. Taslak metni kaydetmeden görünüm değiştirmek metni kaybettirir.

Alıntıdan bir yanıt seçmek için [yerel model kılavuzunu](STUDIO_LOCAL_TR.md) izleyin. Her soru için ayrı izin gerekir.

## Web erişimi

Varsayılan arama ve listeyi yenileme işlemleri internete bağlanmaz. [Anlam araması](STUDIO_SEMANTIC_TR.md) ayrıca izin verildiğinde seçili yerel sunucuyu kullanır. **Kaynak ekle → Web belgesi** tek bir belge için ayrı bir ağ izni ister. Arşivleme hakkına sahip olduğunuz belgeleri seçin. İzin kutusu adres değişince ve her denemede sıfırlanır. **Web kopyasını güncelle** aynı adres için yeniden izin ister. Pencereyi kapatmak gönderilmiş bir isteği iptal etmez.

| Desteklenen sunucu | Bu sürümde izin verilen sayfa yolları |
| --- | --- |
| doc.rust-lang.org | `/book/`, `/reference/`, `/std/` ve `/cargo/` altında .html |
| docs.python.org | `/3/` altında .html |
| www.rfc-editor.org | `/rfc/rfc` ile başlayan .txt |

Örnek belge [The Rust Programming Language · Installation](https://doc.rust-lang.org/book/ch01-01-installation.html). Sunucu sitenin robots.txt dosyasını ve seçtiğiniz sayfanın yolunu, bağlantının IP adresini ve istemci kimliğini görebilir. Yapılandırılmış HTTPS vekili kullanılıyorsa onun güven sınırları da geçerlidir. TLS doğrulaması açıktır. İstemci sorgu parametresi, özel port, kimlik bilgisi ve yönlendirmeyi reddeder. Tarayıcı oturum çerezlerini, arama sorgularını ve proje dosyalarını isteğe eklemez. Güncellemede sitenin daha önce döndürdüğü ETag veya Last-Modified bilgisi kullanılabilir.

Bir robots.txt yasağı, doğrulanamayan cevap veya ağ kesintisinde önceki belge korunur. Otomatik yeniden deneme yoktur. İstek başına süre sınırı 15 saniyedir. robots.txt için 404 veya 410 yanıtı kural bulunmadığı anlamına gelir. Bu denetim telif veya kullanım hakkı vermez. Hedef adres bir arama sorgusundan üretilmez.

## Kayıt ve bellek

- Dizin, proje kimliğine bağlıdır. Başlıklar ve gövdeler Melissa veri dizininde aynı yerel saklama anahtarıyla ayrı ayrı doğrulanarak şifrelenir. Bu anahtara ve dosyalara erişebilen bir yerel hesap kopyaları okuyabilir. Disk şifrelemesi ve hesap güvenliği önemlidir.
- Katalog ve kaynak kimliği eşleşmeden kayıt açılmaz. Güncelleme öncesi sürüm denetlenir. Yeni gövde tamamlandıktan sonra katalog değiştirilir. Eski gövde silinememişse arayüz uyarır. Sonraki değişiklikte doğrulanmış, artık kullanılmayan gövdeyi temizleme tekrar denenir. Bu işlem adli düzeyde güvenli disk silme garantisi vermez.
- HTML içerik düz metin olarak okunur. Betik ve sayfa varlıkları yürütülmez. Sonuçlar otomatik olarak ajana, sohbet geçmişine veya modele eklenmez. Varsayılan arama için hesap ya da API anahtarı gerekmez.
- En fazla 256 kaynak, kaynak başına 512 KiB metin, toplam 32 MiB ve 120.000 metin parçası desteklenir. Parçalar en fazla 2.048 bayttır. Çok uzun bir satırın parça sınırına denk gelen tek terim kaçabilir. Arama önizlemesi 320 karakter, okuma penceresi 4.096 baytla sınırlıdır.
- Rust servisi ilk sorguda bellekte SQLite FTS5 dizini oluşturur. Dizin gövde kopyası tutmaz. Eşleşen metin şifreli kaynaktan yeniden açılır. BM25 ile tam terim ve sınırlı Türkçe–İngilizce sözlük sıralamaları birleştirilir. Numaralı sürüm ve hata kodlarında noktalama korunur. Arama 12 terim ve 320 bayt, isteğe bağlı proje taraması 8 terim ve 256 bayt kabul eder.
- Sonuç listesi en çok 10 arşiv ve 40 proje eşleşmesi gösterir. Proje taraması o istek için dosyaları tek tek işler. Bağımsız **Proje dosyaları** sekmesinin kendi dizini vardır.
- Arşiv penceresi kapandığında dizin serbest bırakılır. Tarayıcı bağlantısı kesilirse son başarılı aramadan yaklaşık iki dakika sonra aynı işlem yapılır. Linux glibc üzerinde kullanılmayan bellek sayfalarının sisteme geri verilmesi ayrıca istenir. İşletim sisteminin takas alanı, tarayıcı belleği veya ekran görüntüleri bu korumanın dışında kalır.

## Terminal ve doğrulama

```sh
./melissa --home "$HOME/.melissa-studio-deneme" --json library --workspace "$HOME/Melissa-Deneme"
```

Liste, proje kimliğini ve güncel katalog sürümünü verir. `library --stdin --workspace` ile çalıştırırken özel sorguyu komut satırına yazmadan standart girişe aşağıdaki yapıda bir JSON nesnesi verin. Örnekteki kimliği ve sürüm sayısını kendi listenizdeki değerlerle değiştirin.

```json
{"action":"use","project":"blake3:…","revision":2,"operation":{"kind":"search","query":"backup"}}
```

`open` işlemi sonucun `id`, `digest` ve `offset` alanlarını alır. Her değişiklikten ve her ağ denemesinden sonra güncel listeyi alın. Terminal ve arayüz aynı yetki denetiminden geçer. Her yeni CLI süreci dizini yeniden kurar. Sıcak sorgu ölçümleri tek bir yerel servis oturumu içindir.

Kaynak deposunda Linux x86-64 ve Python 3.11 veya daha yeni sürüm ile aşağıdaki kontroller tekrarlanabilir. Performans koşumunda isteğe bağlı eşikler, bu Linux deneme ortamı içindir.

```sh
CARGO_PROFILE_RELEASE_STRIP=symbols cargo +1.98.0 build --locked --release -p melissa-cli --bin melissa
export MELISSA_BIN="$PWD/target/release/melissa"
cargo +1.98.0 test --locked -p melissa-cli --lib library:: -- --test-threads=1
python3 -B tools/studio-tests/library_failure.py
STUDIO_DETAILS=library-details.json python3 -B tools/studio-tests/library_quality.py
STUDIO_LIBRARY_WITH_CODE=1 STUDIO_LIBRARY_IDLE_KIB=22528 STUDIO_LIBRARY_PEAK_KIB=49152 python3 -B tools/studio-tests/library_quality.py
STUDIO_LIBRARY_WITH_CODE=1 sh tools/studio-tests/trace_local.sh library
CHROMIUM=/usr/bin/chromium node tools/studio-tests/library.cjs
```

Tarayıcı testinden önce `npm ci --prefix tools/studio-tests --ignore-scripts` ile sabit Playwright sürümünü kurun. Adres denetimi strace gerektirir. **İsteğe bağlı çevrimiçi deneme** için `STUDIO_FETCH_RUST_BOOK=1 python3 -B tools/studio-tests/library_web.py` komutu yukarıdaki Rust belgesini alır, bir kez günceller ve 12 yerel sorgu dener. Site değiştikçe sonuçlar değişebilir.

Otomatik yazım düzeltmesi, PDF, ZIM, OCR, RSS, ekip arşivi, arşiv yedeğini başka cihaza taşıma ve kaynaklardan yerel cevap üretimi henüz bu akışta yok. [Doğrulama kaydı](STUDIO_PROGRESS_TR.md) ve [kaynak ölçümleri](STUDIO_RESOURCES_TR.md) kapsamı açıklar.

## Alıntı seçimi ve sorgu çeşitleri

“Ürün” ile “Ürünler” gibi bazı Türkçe tekil ve çoğul biçimler birlikte aranır. Tam yazılış sıralamada önceliklidir. Bu işlem yaygın isimlerle ve Türkçe karakter içeren bazı sözcüklerle sınırlıdır. Hata kodları, sayılar, dosya adları ve sürümler için ekler türetilmez. Bir soruya yanıt almak istiyorsanız modeli ve paylaşılacak alıntıyı kendiniz seçin. [Tek seferlik model izninin sınırları](STUDIO_LOCAL_TR.md) her yeni soru için geçerlidir.
