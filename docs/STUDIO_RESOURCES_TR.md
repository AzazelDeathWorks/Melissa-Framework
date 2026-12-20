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

## Kişisel ajan sürümünde tekrar ölçüm

Aşağıdaki değerler üç ayrı Linux x86-64 çalıştırmasının ortancasıdır. Önceki tablolar ajan paneli eklenmeden önceki sürüme aittir. Bunlar yalnızca başlangıç değerleridir. Küçük farklar için daha uzun örneklem gerekir.

| İş yükü | Ölçüm |
|---|---:|
| Proje açık, henüz ajan paneli kullanılmamış servis | 10,0 MiB RSS, 7,6 ms hazır olma süresi |
| Ajan panelinin liste isteği sonrasında boş kayıt | 11,2 MiB RSS |
| 24 ajan tanımlanmış, çalışan iş yok | 12,1 MiB RSS, 3 iş parçacığı |
| 24 kayıtlı ajandan biri 24 MiB dosyada tek arama yapıyor | 14,7 MiB tepe RSS, 52 ms geçen süre, 50 ms CPU |
| Aynı aramada süreç okuma ve yazma sayaçlarının farkı | 51.394.073 bayt okuma, 9.319 bayt yazma |
| 24 ajan ve bir arama sonucu için şifreli kayıt | 4.802 bayt |
| 48 MiB proje için şifreli okuma görevi hazırlığı | 16,8 MiB tepe RSS, 602 ms geçen süre, 530 ms CPU |
| Etkileşimli dosya araması, ikinci sorgu | 37,6 MiB RSS, 21 ms sorgu süresi |

İki saniyelik boşta izleme sırasında 24 ajanlı süreçte CPU sayacında artış görülmedi. Bu aralık 60 saniyelik zamanlayıcı uzlaştırmasını kapsamaz. Üç denemede de doğrudan alt süreç örneği sıfırdı. Çok sayıda kayıt, eş zamanlı model çalıştırma anlamına gelmez. Gerçek model deneyi ayrıdır.

Önceki ölçümde boşta servis 9,0 MiB, ikinci etkileşimli arama 36,6 MiB kullanıyordu. Her ikisi de izlenecek. Tek sorguluk ajan araması ilk geliştirme derlemesinde geçici tam indeks kuruyordu. Aynı 24 MiB veride ortanca tepe RSS 63,5 MiB idi. Bir seferde tek dosya okuyup en iyi beş sonucu saklayan sürümde 36,1 MiB oldu. Geliştirme derlemelerinde yaklaşık %43,2 düşüş ölçüldü. Aynı deneyde başlangıç belleği de değişti. Gözlenen düşüşün tamamı tek etkene bağlanamaz. Bu karşılaştırmada yalnız geliştirme sürümleri birbirleriyle kıyaslandı.

### Yerel model ve tarayıcı

Deneme için ayrı bir veri dizini, llama.cpp b13526, iki CPU iş parçacığı, 4096 bağlam, tek yuva ve Qwen2.5-Coder-0.5B-Instruct Q4_K_M kullanıldı. Model sunucusu çevrimdışı kipte çalıştı. Üç yeni süreç grubunun her birinde bir yerel API sorusu ve bir ayrı Chromium sorusu denendi. Seçili model ve sunucu dağıtım arşivine dahil edilmedi.

| Ölçüm | Ortanca |
|---|---:|
| İlk soru sonunda Melissa tepe RSS | 15,5 MiB |
| İlk soru sonunda yerel model sunucusu tepe RSS | 627,3 MiB |
| İkinci soru sonrasında başsız Chromium süreçleri toplam PSS | 336,1 MiB |
| İlk model isteğinde geçen süre | 1.132 ms |
| Model sunucusu hazır olma süresi | 709 ms |
| İlk sorguda sağlayıcının bildirdiği token | 164 giriş ve 6 çıkış |

RSS bir sürecin bellekteki sayfalarını, PSS paylaşılan sayfaların oransal payını gösterir. Bu farklı zamanlardaki değerler toplanarak bir toplam tepe değeri elde edilemez. Tarayıcı ve model sunucusunun yükü çekirdekten belirgin şekilde büyüktür. Bu deney genel model kalitesini veya diğer uygulamalara göre token üstünlüğünü göstermez. Kaynaklar test projesiyle sınırlıdır.

Tarayıcısız ayrı bir çalıştırmada Python test aracı, Melissa ve yerel model için strace ile gözlenen tüm IP hedefleri 127.0.0.1 ve ::1 oldu. Bu işlem ağ adreslerini denetler. Ağ bayt bütçesini, ayrı çalışan bilinmeyen sağlayıcıları veya tüm makineyi kapsamaz. Chromium kontrollerinde test sayfasından başka bir adrese giden istek görülmedi. Ölçümlerin tekrar komutları [kişisel ajan kılavuzunda](STUDIO_AGENTS_TR.md) yer alır.

## Şifreli arşiv ve proje araması · Linux x86-64

Aynı Linux ortamında Rust 1.98.0 ile iki optimize edilmiş arşiv derlemesini üçer kez çalıştırdık. İlk derleme arşivi kapatınca SQLite dizinini kapatıyordu. Bellek ayırıcı boş sayfaları işlemde tutabiliyordu. İkinci derlemede Linux glibc üzerinde boş sayfalar geri isteniyor. Arşiv içinden isteğe bağlı proje taraması dosyaları tek tek işliyor. Her konum kaydı 16 bayttan 12 bayta indi. İki derleme arasında sözlük de genişledi. Sonuçlar birlikte yapılan değişikliklere aittir.

Veri setinde 40 farklı kaynakta 100.000 paragraf var. Ayıklanmış metin 9.561.150 bayt. Şifrelenmiş dosyaların toplamı 9.574.445 bayt. Karşılaştırmada üç çalıştırmanın ortanca değeri kullanıldı. RSS yalnız Melissa hizmeti içindir. Tarayıcı, model ve sanal makine bu yük testinde başlatılmadı.

| Ölçüm | İlk arşiv derlemesi | Son derleme |
| --- | ---: | ---: |
| İlk sorgudan hemen sonra RSS | 33,1 MiB | 31,1 MiB |
| Yalnız arşiv, kapattıktan iki saniye sonra RSS | 29,4 MiB | 15,8 MiB |
| Arşiv ve 24 MiB projede arama bitiminde tepe RSS | 59,9 MiB | 33,0 MiB |
| Birlikte arama sonrası arşiv kapalı, iki saniye sonra RSS | 57,8 MiB | 17,0 MiB |
| İlk sorgu ve dizini kurma | 442,4 ms | 410,5 ms |
| Sıcak sorgu p95 | 1,75 ms | 2,23 ms |
| İsteğe bağlı proje taraması | 166,8 ms | 23,2 ms |

Arşiv kapandıktan sonraki RSS yalnız arşivde %46,4, arşiv ve kod birlikte arandığında %70,6 düştü. Üç çalıştırmada geniş kelime sorgularının en yavaşı 50,1 ms sürdü. Ölçümler makine yüküne duyarlıdır. 240 sorgu ile 200 kaynak açma işlemi birlikte 570 ms işlemci süresi, 100.673.154 bayt mantıksal okuma ve 0 bayt çekirdek yazma sayacı artışı gösterdi. Okumalar dosya sistemi önbelleğinden gelebilir. Kapattıktan sonra iki saniyelik boşta CPU artışı 0 ms. Örnekleme anında alt süreç görülmedi. strace bağlantı ve gönderim izinde yalnız 127.0.0.1 görüldü. Web güncellemesi ayrı bir deneyde çalıştırıldı.

Ayrı başlangıç denemesinde üç çalıştırmanın ortancası 9,494 ms, iki saniye sonraki RSS 10,1 MiB, iş parçacığı sayısı 3. 48 MiB dosyalı görev hazırlığında tepe RSS 17,2 MiB. Arşiv ve kod bir aradayken test sınırları kapattıktan sonra 22 MiB ve yeniden açma dahil tepe 48 MiB. Bunlar bu sabit yük için geri gidiş denetimidir. Her cihazda genel üst sınır taahhüdü yoktur.

[Komutlar ve kapsam](STUDIO_LIBRARY_TR.md). Ham günlüklerde ilk derleme için 1–3, son derleme için 10–12 numaralı kayıtlar ve ikili dosyaların SHA-256 özetleri bulunur. p95, her turdaki 240 sıcak sorgunun yüzde 95 değerlerinin ortancasıdır. Benzetim verileri anlam modeli veya bağımsız kullanıcı sorgularındaki başarıyı kanıtlamaz.

## Anlam araması içeren sürüm · Linux x86-64

Aynı komutlarla üç hizmet başlangıcının ortancası 10,94 ms ve iki saniye sonraki RSS 10,2 MiB oldu. Servis üç iş parçacığı kullandı. İki saniyelik boşta işlemci süresi ortancası 10 ms. Önceki ölçüm 0 ms idi. Çekirdek saatinin tek adımı 10 ms. 48 MiB görev hazırlığı için ortanca tepe RSS 17,6 MiB.

Önceki 100.000 parça ve 24 MiB proje deneyi bu çalıştırılabilir dosyada bir kez daha geçti. Model çağrısı olmadan 200 hedef alıntı doğrulandı. Cevapsız 40 sorgu boş döndü. Sıcak arama p95 değeri 1,72 ms, tepe bellek 33,0 MiB ve kapattıktan iki saniye sonraki RSS 17,4 MiB oldu. Bunlar tek bir regresyon denemesidir.

[Anlam araması ölçümünde](STUDIO_SEMANTIC_TR.md) aynı anda yalnız bir yerel model çalıştı. Soğuk sorguda model sunucusu zaten hazırdı. Studio ve model ayrı süreçler olarak izlendi. BGE-M3 ile ikinci gruptaki 32 sorgu ve alıntı doğrulamaları boyunca Melissa 110 ms, model sunucusu yaklaşık 12,4 saniye CPU harcadı. Ölçüm dışındaki hassasiyet karşılaştırması ek model çağrıları yapar. Ağ denetimi için BGE-M3 deneyi strace ile ayrıca tekrarlandı. Test uygulaması, model ve Melissa süreçlerinde yalnızca 127.0.0.1 ve ::1 adresleri görüldü. Belge indirme ayrı bir sınamadır.

## Düşük bellekli yerel model denemesi · Linux x86-64

[Başlatıcı ve yeniden üretme komutları](STUDIO_LOCAL_TR.md) · Aynı 0,5 milyar parametreli Qwen2.5-Coder Q4_K_M dosyası, iki hesaplama iş parçacığı ve CPU kullanıldı. Sunucu ve ağırlıklar pakete dahil değildir. Aşağıdaki sonuçlar yalnız bu cihaz ve iş yükü için geçerlidir.

| Süreç ve işlem | Ölçüm |
| --- | --- |
| Üç ayrı başlangıçta yerel servis | Ortanca 10,3 MiB RSS, 7,2 ms hazır olma süresi, 3 iş parçacığı |
| 48 MiB proje görevi | Ortanca 17,4 MiB tepe RSS, 550 ms CPU |
| 24 MiB proje araması | En yüksek 38,4 MiB RSS |
| 512 bağlamla bir alıntı sorusu | Ortanca 17,9 MiB servis tepe RSS, 10 ms servis CPU |
| Aynı sorunun ardından tarayıcı | Ayrı Chromium denemesinde 9 süreç ve toplam 323,8 MiB PSS |

### Bağlam kapasitesinin etkisi

Her bağlam boyutu için üç ayrı sunucu ve profil açıldı. Deneme sırası 4096, 512, 512, 4096, 4096, 512 idi. Bu karşılaştırmada normal llama.cpp komutu kullanıldı. Modele her turda aynı satır, soru ve yönerge gönderildi. Aynı üçüncü satırdaki kod doğrulandı. Sunucunun bildirdiği girdi ve çıktı sayıları 90 ve 10 token oldu.

| Bağlam | Model tepe RSS | Yanıt süresi | Model CPU | Yerel servis tepe RSS |
| ---: | ---: | ---: | ---: | ---: |
| 4096 | 622,8 MiB | 935 ms | 1720 ms | 17,6 MiB |
| 512 | 580,1 MiB | 994 ms | 1610 ms | 17,9 MiB |

Küçük bağlamda ortanca model tepe RSS farkı 42,7 MiB. Daha küçük bir bağlam uzun soruyu reddedebilir. Ortamda başka derleme ve test işleri çalışabildiği için hız karşılaştırmaları genellenemez. Token veya ücret tasarrufu bu ölçümden çıkarılamaz.

### Sunucu uykuya geçtiğinde

Ayrı Rust başlatıcı denemesinde iki saniyelik uyku süresi ayarlandı. Her yanıttan dört saniye sonra aynı sunucu süreci ölçüldü. Model ve arama seçimleri sabit tutuldu.

| Model | İlk yanıttan sonra RSS | Boşta RSS aralığı | Uykudan sonraki sorgu sayısı | Uyanma dahil ortanca yanıt |
| --- | ---: | ---: | ---: | ---: |
| Qwen2.5-Coder | 580,5 MiB | 65,7–74,8 MiB | 8 | 1766 ms |
| Qwen3 Embedding | 740,2 MiB | 66,2–73,4 MiB | 2 | 1198 ms |
| BGE-M3 | 754,6 MiB | 145,8–146,0 MiB | 2 | 1590 ms |

Uyku denemelerinde dış bağlantı yolu bulunmayan ayrı bir ağ ortamı kullanıldı. Sekiz sohbet denemesindeki en uzun yanıt 7174 ms sürdü. Uyanma süresi sunucunun yeniden yükleme, çıkarım ve alıntı doğrulamasını içerir. Model belleği tamamen sıfırlanmaz. Dosya önbelleğindeki sayfalar sistem belleğinde kalabilir. RSS ve PSS toplanarak toplam cihaz maliyeti hesaplanamaz. Sanal makine bu denemelerde çalışmadı.

512 bağlamlı normal sunucu ölçümünde bir soru, yeniden teslim reddi, arama ve tekrar açma boyunca ortanca 15512 bayt geri döngü trafiği kaydedildi. Serviste çekirdeğin bildirdiği depolama okuma ve yazma farkları 0 ve 8192 bayttı. Bir saniye boşta servis CPU süresi 0 ms, model CPU süresi 0 ms oldu. Sıfır değerler sayaç çözünürlüğüne ve işletim sistemi önbelleğine bağlı olabilir.

### Türkçe yanıt kontrolü

18 elle yazılmış örnekte kullanıcı tarafından seçilen satır sabitlendi. 12 cevaplı sorudan 10 tanesinde gösterilen alıntı beklenen ifadeyi içerdi. Tam olarak beklenen kısa ifadeyi döndürenlerin sayısı 6. Cevabı olmayan 6 sorunun tamamında sonuç boş kaldı. Renk ve klavye kısayolu sorularına da doğrulanabilen bir yanıt gelmedi. Daha önce ilgisiz bir satırın seçildiği gözlendiği için tam alıntı ve kaynağa erişim birlikte gösterilir. Sayılar bağımsız kalite veya genel güvenilirlik ölçümü sayılmaz.
