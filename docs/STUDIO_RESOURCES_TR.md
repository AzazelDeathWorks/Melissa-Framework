# Melissa Studio kaynak ölçümleri

## Linux x86-64

Ölçüm, tek Melissa sürecini kapsar. Kullanılan derleyici Rust 1.98.0. Tarayıcı, model sunucusu, Docker ve sanal makine bu sayılara dahil değildir. Boştaki bellek, model seçilmemiş yerel servisin iki saniye sonraki RSS değeridir. Çekirdek zaman sayacının çözünürlüğü 10 ms. Sıfır örneği bu çözünürlükte ölçülebilir artış olmadığını gösterir.

### Görev hazırlama

48 dosyadan oluşan 48 MiB kaynak ağacında her deneme yeni bir veri dizini kullanır. Gerçek terminal komutu dosya kimliklerini tarar, kaynak içeriğini şifreli depoya alır ve bir okuma görevi oluşturur. Bu ölçüm modelin problem çözdüğü veya mikro sanal makinenin çalıştığı süreyi kapsamaz.

| Optimize derleme | Başlangıç | Boşta RAM | Görev tepe RAM | CPU süresi | Geçen süre |
| --- | ---: | ---: | ---: | ---: | ---: |
| Deneme 1 | 4,8 ms | 9,5 MiB | 17,2 MiB | 500 ms | 663 ms |
| Deneme 2 | 4,5 ms | 8,9 MiB | 16,5 MiB | 520 ms | 589 ms |
| Deneme 3 | 19,1 ms | 9,0 MiB | 17,0 MiB | 430 ms | 507 ms |

**Ortanca** · Boşta 9,0 MiB, görev sırasında 17,0 MiB tepe bellek, 500 ms CPU ve 589 ms geçen süre. Üç çalışmada da boşta ve görevde üç iş parçacığı gözlendi. Boşta iki saniyelik aralıkta ölçülebilir CPU artışı görülmedi. Başlangıç, uygulama sürecinin başlatılmasından yerel sunucunun hazır olduğu satıra kadar geçen süreyi gösterir. Tarayıcı açılışı dahil değildir.

İlk iki geliştirme ölçümünü birer tam denemeyle sınırladık. Eski sürümün ikinci turunu durdurduk. Ara sürümün ikinci turunda derleme değiştiği için o turu da durdurduk. Tabloda yalnızca başarıyla sonuçlanan komutlar var. Test aracı ilk sürümde sunucunun çıktı kanalını erken kapatabildiği için boşta tüketimi ayrıca ölçtük. Zaman farkları eş zamanlı derlemelerden etkilenebilir. Model kalitesi veya genel ürün hızı hakkında bu örnekten sonuç çıkarılamaz.

| Geliştirme derlemesi | Görev tepe RAM | CPU süresi | Okuma miktarı | Geçen süre |
| --- | ---: | ---: | ---: | ---: |
| Önceki sürüm `8c464c1` | 131,1 MiB | 378,00 sn | 1.608,7 MiB | 437,41 sn |
| Dosyalar tek tek okundu | 32,4 MiB | 384,29 sn | 1.512,7 MiB | 466,25 sn |
| Tek tek okuma ve toplu şifreli kayıt | 36,4 MiB | 42,82 sn | 336,4 MiB | 52,32 sn |

İlk değişiklik tepe belleği düşürdü. CPU zamanı ve geçen süre o ölçümde yükseldi. Toplu kayıtta her dosyanın yayımlanmasından önce tüm geçmişi baştan okuma maliyeti kaldırıldı. Kayıt işleminden önce kota ve tekil dosya kimliği kontrol edilir. İşlem sonundaki doğrulama şifreli içeriklerin tamamını ve kayıtları kapsar. Veritabanı kaydı bu doğrulamadan sonra kalıcılaşır. Kesintide sahipsiz kalabilen şifreli nesneler kotaya dahildir.

### Proje araması

Aynı Linux makinesinde arama optimizasyonundan önceki ve sonraki iki optimize derleme üçer kez çalıştırıldı. Tabloda her geçişin ortanca değerleri gösterilir. İkinci satırın CPU ve okuma sayaçları ilk sorguyu da içerir.

| Dizin | Sorgu | Son RSS | Tepe RSS | Sorgu süresi | Toplam CPU | Toplam okuma |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Önceki | 1 | 60,0 MiB | 60,0 MiB | 544 ms | 270 ms | 48,0 MiB |
| Önceki | 2 | 61,6 MiB | 61,6 MiB | 49 ms | 290 ms | 96,0 MiB |
| Yeni | 1 | 35,6 MiB | 35,6 MiB | 50 ms | 40 ms | 49,0 MiB |
| Yeni | 2 | 36,6 MiB | 36,6 MiB | 20 ms | 60 ms | 98,0 MiB |

Tek metin kopyası saklayan yeni dizin belleği azalttı. Kaynak satırını güncel dosyadan doğrulamak için bu örnekte sorgu başına yaklaşık 1 MiB ek okuma yapıldı. İlk aramada küçük harfe dönüştürme için ASCII metinlerin kendi tamponu kullanıldı. Türkçe karakterleri olan metinler Unicode dönüşümünden geçiyor.

Arama deneyi, 24 adet 1 MiB dosyaya ve tek dosyanın sonuna eklenen bir anahtar sözcüğe dayanır. Aynı sorgu iki kez gerçek yerel HTTP hizmetine gönderilir. Her denemede eşleşme, özgün metin ve ikinci sorguda değişen dosya sayısının sıfır olduğu doğrulanır. Sonuçlar sıralanırken en fazla 40 eşleşme tutulur. Her eşleşen dosyanın orijinali bir kez yeniden okunur ve görünen metnin hâlâ geçerli sürüme ait olduğu doğrulanır. İkinci tarama Linux üzerinde yeniden okuma gerektirir. Arama isabeti ayrı ölçülecektir.

### Tekrar üretme

Depo kökünde aşağıdaki komutlar kullanılır. Ölçüm aracı yalnız Linux üzerinde `/proc` ve `getconf CLK_TCK` ile çalışır. Okuma ve yazma miktarları süreç sayaçlarıdır. İşletim sistemi önbelleği dahil olduğu için fiziksel disk trafiği ayrıca ölçülmelidir.

```sh
export CARGO_PROFILE_RELEASE_STRIP=symbols CARGO_INCREMENTAL=0
cargo +1.98.0 build --release --locked -p melissa-cli --bin melissa
rustc +1.98.0 --edition=2024 -O tools/studio-tests/resources.rs -o target/studio-resources
STUDIO_MAX_IDLE_KIB=32768 STUDIO_MAX_TASK_KIB=65536 STUDIO_MAX_THREADS=4 \
STUDIO_MAX_READ_CHARS=536870912 STUDIO_MAX_IDLE_CPU_MS=25 \
target/studio-resources target/release/melissa
STUDIO_SEARCH_ONLY=1 target/studio-resources target/release/melissa
```

Varsayılan üç yeni süreçtir. `STUDIO_TRIALS=1` tek deneme, `STUDIO_IDLE_ONLY=1` yalnız boşta ölçüm çalıştırır. Geliştirme derlemesi için `CARGO_PROFILE_DEV_DEBUG=0` ile `--release` seçeneğini çıkarın ve `target/debug/melissa` kullanın. Linux otomatik testinde geliştirme sürümü için ilk eşikleri 40 MiB boşta, 64 MiB görev sırasında, en fazla dört iş parçacığı, 512 MiB süreç okuması ve iki saniye başına 25 ms boşta CPU olarak belirledik. Bunlar ilk gerileme kontrolleridir. Gerçek donanımdaki uzun süre, tüm alt süreçler, ekran, ağ, model, VM, Windows ve macOS ölçümleri tamamlanana kadar sistem geneli kaynak hedefi açık kalır.
