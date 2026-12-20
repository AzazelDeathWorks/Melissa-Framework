# Melissa Studio uygulama ve doğrulama kaydı

**Durum** · Linux x86-64 için kişisel deneme sürümü. 11 aşamalı hedef açık. Bu dalda #29 ve #28 birleştirildi. GitHub ana dalı, yayımlanmış demo ve kullanıcıların gerçek cihazları değiştirilmedi. [Yerel deneme kılavuzu](CLI_DESKTOP_TR.md) ile bir deneme klasöründe başlanabilir.

## 11 aşamanın durumu

| Aşama | Doğrulanan bölüm | Kalan kabul koşulu |
| --- | --- | --- |
| 1. Ortak çekirdek | Ayrı derlemeler, iki PR'ın birleşimi, aynı depodaki CLI ve GUI görevi, kapsam ve tekrar onay kontrolleri | Üç işletim sisteminde onay, iptal, uygulama ve geri alma eşdeğerliği |
| 2. Yerel Studio | Koyu arayüz, proje, sohbet, ayarlar, model çifti, kaynak satırları, görev paneli, uygulama ve geri alma incelemesi. Tarayıcı ve terminal aynı Rust servisini kullanıyor | Çevrimdışı gerçek modelle düzeltme, yalıtılmış test, ikinci uygulama onayı, terminal ve geri alma yolculuğu. macOS ve Windows kurulumu |
| 3. Kişisel ajanlar | [Kişisel ajanlar](STUDIO_AGENTS_TR.md), süreli ve kalıcı kayıtlar, izin ve hak denetimi, özel not, gecikmeli arama ve tek devir, proje değişikliği ve tekrar koruması | Çalışan işe durdurma sinyali, paylaşımlı hafıza, cihaz servisi, yazma yetkili geliştirme ajanlarıyla birleştirme |
| 4. Model ve Fusion | Normal kullanım seçilen modele bağlı. Farklı uygulayıcı açık onay gerektiriyor. Kaydedilen çift yeniden açılabiliyor. Yerel soru ve kaynak bulma sınandı | Gerçek sağlayıcılarla karşılaştırmalı görev ölçümü, onaylı iki rolü birlikte önerme, Unix sistem anahtar kasaları |
| 5. Arama | [Proje arşivi](STUDIO_LIBRARY_TR.md), çevrimdışı kod ve belge araması, tek seferlik izinle web kopyası, Türkçe ve İngilizce terimler, kaynak satırı, sürüm ve değişiklik denetimi, 100.000 parçada 240 sentetik sorgu ve [isteğe bağlı anlam araması](STUDIO_SEMANTIC_TR.md) | Bağımsız gerçek soru seti, büyük anlamsal dizin, gelişmiş belge biçimleri, ekip ve cihaz izinleri, kaynaklı yerel cevap |
| 6. Performans | Beş türde 12 sabit görev ve bağımsız kontroller hazır. Dosya tarama, şifreli toplu kayıt ve süreç tüketimi için Rust ölçümleri eklendi | Aynı koşullarda model çalıştırmaları ve kabul başına hız, kalite, token ve maliyet raporu |
| 7. Yalıtım | Sohbet görevleri için ayrı kopya, ikinci onay, kullanıcı değişikliği koruması, tekrar istekleri, temizleme ve geri alma sınandı | Tüm teknik giriş noktalarında eşdeğer koruma, süreç kaynak sınırları, kesintilerde ayrıntılı uzlaştırma. Linux KVM ve Firecracker, Apple Virtualization ve Windows sanallaştırma testleri |
| 8. Ekip ve kanallar | Bu sürümde hizmet yalnız yerel adrese bağlı | Ekip odaları, telefon, WhatsApp ve gruplar, SMS, iMessage, Telegram ve Discord için resmi hesap, bölge, teslim ve iptal kontrolleri |
| 9. Kişisel cihaz ağı | Tek makinede tekrar teslim ve yeniden başlatma sınandı | Eşleme, erişim iptali, çevrimdışı devir ve iki cihaz arasında tek sonuç |
| 10. Ek araçlar | Depoda araç sözleşmeleri ve eklenti kayıtları var | Alternatif çözüm karşılaştırması, yerel ses, izinli pencere ve tarayıcı, medya, mini uygulamalar, imzalı paketler ve isteğe bağlı mağaza |
| 11. Sürüm | Linux deneme paketi, otomatik Chromium kontrolleri, 20 sunucu yeniden başlatmasıyla 1.000 yerel işlem | Uzun süreli yük, cihaz ve kanal kesintileri, 720 iç deneme, üç sistemde temiz kurulum, yedekleme, güncelleme ve geri dönüş, imzalı beta ve kararlı sürüm |

## Ortak kaynak hedefi

Tüm aşamalarda düşük RAM, işlemci, disk ve ağ kullanımı kabul ölçütüdür. Çekirdek, servisler, indeksleme, ajanlar ve ölçümler için Rust tercih edilir. Aynı veri ve iş yükünü tekrarlayarak boşta ve yük altında bellek, başlangıç süresi, CPU zamanı, süreç ve iş parçacığı sayısı, G/Ç ve ağ ayrı izlenir. Tarayıcı, model ve sanal makine giderleri ayrıca raporlanır. Doğrulama, veri koruması veya izin denetiminden ödün vererek ölçüm hedefi tutturulmaz. [İlk Linux ölçümü](STUDIO_RESOURCES_TR.md) kapsamı ve tekrar komutlarını içerir.

**Bir sonraki doğrulama** · Temiz kurulumda cihaz içi model ve yalıtılmış yürütücüyle gerçek kod düzeltme. Ardından çalışan ajan işlerini durdurma ve paylaşımlı hafıza sınırları. Hesap, donanım veya ücretli erişim gerektiren testler kendi kanıtı gelene kadar açık kalır.

## Başlangıç sürümleri

| Kaynak | Git sürümü | CLI kütüphane testleri geçti / atlandı | Python Harness Lab |
| --- | --- | --- | --- |
| main | f184efb | 58 / 8 | 14 |
| #28 | c8d3a62 | 58 / 8 | 14 |
| #29 | 57239f1 | 114 / 41 | 15 |
| Birleşim | 73f160d | 114 / 41 | 15 |

İlk paralel denemede farklı sürümler aynı Cargo çıktı klasörünü kullandığı için dosya okuma hataları görüldü. Her çalışma ağacını ayrı bir hedef dizininde yeniden derleyince tablodaki sonuçlar elde edildi. Sonraki karşılaştırmalarda her sürümün bağımsız çıktı dizini olmalı.

## Testlerin kanıtladığı sınırlar

- **K01 ve K07** · Terminalde oluşturulan kimlik, durum, proje, bütçe, kaynak ve onay yerel API üzerinden doğrulandı. Yeniden açılan hizmet aynı kaydı okudu.
- **K02 ve K10** · Modelle konuşmadan Türkçe metin ve kod sembolü arandı. Kaynak satırı açıldı. İçeriği değişen dosyaya eski bağlantı reddedildi. Silinen dosya, ikili içerik ve gizli ortam dosyası arama sonucunda görünmedi. Çevrimdışı model üretimi ayrıca sınanacak.
- **K03, K05 ve K11** · Yeniden açılan inceleme aynı görevi kullandı. Yanlış görev, değişen kapsam, değişen kaynak ve eski konuşma korumaları ayrı testlerde geçti. İkinci onay, yanlış özet, proje ve kopya değişikliği, tekrar teslim ve yarım kalmış işlem kayıtları sınandı.
- **K04 ve K08** · Mevcut çekirdekte hata, kaynak sürümü ve seçili değişiklikleri geri alma kontrolleri var. Arayüz sonuç belirsizse başarı göstermiyor. Teslim sınırında test verisi kullanılarak Chromium ve yerel servis üzerinden aktarım, temizleme, sayfa yenileme ve geri alma sınandı. Dosyalar ve şifreli işlemler gerçek. Modelin çözüm üretmesi ile yalıtılmış kontrollerin çalışması bu deneye dahil değil.
- **K06** · İptal yanıtı okunmadan yerel bağlantı kapandı. Kalıcı durumu kontrol edilen sunucu 20 kez yeniden başlatıldı. Her turda 10 tekrar iptal, 10 eski onay, 10 gecikmiş sohbet isteği, 10 eski sağlayıcı seçimi veya silme işlemi ve 10 kayıt okuma sınandı. Bu 1.000 işlem içinde aynı görevin sürümü, bütçesi ve kaynak özeti korundu. Cihaz değişimi, disk dolması ve dış mesajlaşma kapsam dışında kaldı.
- **K09 ve K12** · Model, rol, süre ve bütçe sınırları yerel sözleşmelerle kontrol edildi. Gerçek kota tükenmesi, sağlayıcı faturası ve ücretli karşılaştırma çalıştırılmadı.

## Tekrar üretme

Linux x86-64 üzerinde Rust 1.98.0, Node.js 24 ve Chromium kullanıldı. Rust derlemelerinde kilit dosyası korundu. Uygulama testleri ve ölçüm fikstürleri gerçek hesap kullanmaz.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo +1.98.0 fmt --all -- --check
cargo +1.98.0 check --locked --workspace --all-targets
cargo +1.98.0 test --locked -p melissa-cli -- --test-threads=1
cargo +1.98.0 build --locked -p melissa-cli --bin melissa
python3 -B -m unittest discover -s tools/tests -p test_studio_pilot.py
npm ci --prefix tools/studio-tests --ignore-scripts
CHROMIUM=/usr/bin/chromium npm test --prefix tools/studio-tests
CHROMIUM=/usr/bin/chromium cargo +1.98.0 test --locked -p melissa-cli --lib staging:: -- --include-ignored --test-threads=1
```

Tarayıcı testleri yeni bir profil ve geçici proje açar. Chromium konumu farklıysa değişkeni uyarlayın. Olay akışındaki bağlantı kaybı ve tekrar bağlanma bildirimleri test tarafından tetiklenir. Kayıt ve içerik tarayıcıya gerçek yerel servisten gelir. İptal yanıtının kaybedilmesi Rust testinde doğrudan TCP bağlantısı kapatılarak denenir.

## Ölçüm seti

```sh
python3 -B tools/studio_pilot.py ../studio-pilot-12 --max-case-micro-usd 100000
```

Komut yalnızca yeni bir dizinde test projeleri ve özel tarifler oluşturur. Üç hata düzeltme, üç çok dosyalı değişiklik, iki test yazma, iki inceleme ve iki küçük özellik görevini kapsar. Her görev için 2 açık kontrol ve en az 3 ayrı kabul kontrolü vardır. Tüm görevlerde kaynak ağaçları, referans çözümleri ve negatif kontroller ayrı tutulur. Pilot kimliği aşağıdadır.

```text
87430d2141996a7f5d22d91fce406ee03915039fc115b980562ac5d5cb8cb588
```

0,10 USD yalnızca tarif başına örnek üst sınırdır. Harcama yetkisi 0 USD'dir. Bu küçük, tekrar üretilebilir set altyapıyı kontrol eder. Dış karşılaştırmalarda bağımsız görevler ve gizli kabul ölçütleri gerekir. %30 daha az token, %25 daha düşük maliyet, %20 daha kısa ortanca süre, ilk denemede 5 puan artış ve aramada %90 isabet henüz hedef düzeyindedir.

## Sürüm sınırları

- Bu ortamda KVM aygıtı yoktu. Temel Docker imajı doğrulandı. Ek SDK ve dil sunucusu imajlarıyla yalıtım testi açık.
- Mac, Mac mini, Windows ve telefon üzerinde kurulum yapılmadı. Tarayıcıda 390 ve 1440 piksel genişlikte çalıştırılan testler cihaz uyumluluğunu tek başına doğrulamaz.
- Birleşim dalı yereldir. İmzalı kurucu veya çevrimiçi yayın oluşturulmadı. Eski tarayıcı demosu yerel makineye erişmez.

## Ayrı çalışma kopyası ve düşük kaynak tüketimi · 08867a9

Sohbetten başlatılan geliştirme görevlerinde ilk yazma yalnız çalışma kopyasında gerçekleşir. Proje yolu, başlangıç dosyalarının kimlikleri ve içerik özetleri ilk onaya bağlanır. Teslim edilen sürüm, ana projeye aktarılmadan önce yeniden kontrol edilir. Terminal ve tarayıcı aynı dosya, iş türü ve içerik için aynı inceleme özetini üretir. Dosya değişirse eski onay geçersizdir. İşlem niyeti dosya yazımından önce kaydedilir. Sonucu kesinleşmeyen bir işlem otomatik tekrarlanmaz. Çok dosyalı aktarımın kısmen uygulanabilme riski sürüyor.

| Kontrol | Sonuç |
| --- | --- |
| Rust biçimlendirme, çalışma alanındaki tüm hedefler ve JavaScript sözdizimi | Geçti |
| CLI ve GUI varsayılan Rust testleri | 173 geçti, 42 varsayılan olarak atlandı |
| Ayrı kopya grubu, Chromium dahil | 11 geçti. 10 tanesi yukarıdaki CLI grubunda da var |
| Depo, yerel kayıt ve kod kalitesi testleri | İlk geçişte 169 geçti. Taşınabilirlik düzeltmelerinden sonra aynı 176 testten 171 tanesi geçti, 5 tanesi başarısız. Ayrıca 2 canlı sağlayıcı testi atlandı |
| Yerel hizmet kesintisi | 20 yeniden başlatmada 1.000 yerel işlem, CLI testlerine dahil |
| Linux kaynak testi | 48 MiB görev ve 24 MiB arama. [Ölçümler ve yöntem](STUDIO_RESOURCES_TR.md) |

Beş açık test, bir dil sunucusu döngüsü, salt okunur Git ve dil sunucusu rolleri, yalıtılmış işlem iptali, 1.024 dosyayı aşan yeniden düzenleme ve çakışmalı Git durumunun çalıştırıcıya aktarımıyla ilgilidir. Sabit temel imaj yerel olarak doğrulandı. Docker bu ortamda bellek, CPU ve süreç sayısı sınırlarını uygulayamadığını bildirdi. Çalıştırıcı bu durumda işlemi güvenli kabul etmiyor. İstenen SDK ve dil sunucusu imaj kimlikleri de deneme sırasında mevcut değildi. Doğrulama gereksinimleri korundu. Fiziksel cihaz, desteklenen Linux sanallaştırma altyapısı ve sabitlenmiş araç zincirleriyle tekrar koşulmalıdır.

```sh
cargo +1.98.0 test --locked --no-fail-fast -p melissa-local-store -p melissa-code-quality -p melissa-repository -- --test-threads=1
```

İmzalı dağıtım, gerçek yerel modelle uçtan uca proje kabulü ve üç platformda sistem kaynaklarının doğrulanması açık. Bu paket Linux geliştirme denemesidir.


## Kişisel ajanların Linux doğrulaması

- Ajan sürümünün CLI ve GUI testlerinde 185 başarı ve 42 varsayılan atlama var. Yeni 12 test şifreli durum, yaşam süresi, proje kimliği, işlem çakışması, yanlış model, yetkisiz istek, çıktı sınırı, devir ve kesintiyi kapsıyor.
- İki ayrı Studio süreciyle aynı zamanlanmış iş tek kez tamamlandı. Terminalin oluşturduğu işin kimliği ve kalan hakları arayüzden okunan değerlerle uyuştu. Tarayıcıya 390 ve 1360 piksel genişlikte bakıldı.
- Yalnız deneme için kurulan yerel Qwen2.5-Coder-0.5B-Instruct Q4_K_M modeli gerçek dosya içeriğinden bir proje kodu buldu. Dosya adı ve satır numarası Rust aramasından alındı. İzin iptali, yeniden teslim ve özel not ayrımı sınandı. Program kullanıcının ayarlarına kendiliğinden bir model eklemez.
- Sonuçlar tek bir kaynak sorusuna aittir. Kapsamlı kod değişikliği, yalıtılmış test, otomatik hata düzeltme ve karşılaştırmalı başarı ayrı doğrulama gerektirir. Önceki beş yalıtım testinin bağımlılıkları hâlâ eksik.

- Depo ve dosya sistemi için seçilmiş 59 test geçti. Ayrı kopya grubundaki 11 kontrol, normalde atlanan Chromium kontrolü dahil, tekrar geçti. On tanesi 185 sayısına dahildir. Ajanlı sürümün [kaynak ölçümleri](STUDIO_RESOURCES_TR.md) ayrı tabloda yer alır.

## Proje arşivi · Linux geliştirme paketi

- MF-09 ve MF-11 kapsamında [arşiv ve kod araması](STUDIO_LIBRARY_TR.md), izinli HTTPS indirmesi, koşullu yenileme, değiştirme ve silme işlevleri eklendi. MF-12 için sözcük tabanlı ilk ölçüm ve ayrı soru denemesi var. Bu ilk sürümde çok dilli gömme modeli seçimi ve bağımsız kalite ölçümü açıktı.
- CLI paketinde 196 test geçti, 42 test varsayılan olarak atlandı. Ayrı çalıştırılan 11 çalışma kopyası kontrolü geçti. Bunların 10'u varsayılan grupta da var. Arşiv için 11 Rust testi geçiyor. Türkçe karakterler, satır konumu, adres ve sürüm ayrımı, sitenin erişim kuralları, içerik bütünlüğü, silme, süreli dizin ve eski sürümden yeniden açma denetlendi. Tüm çalışma alanında biçim ve derleme kontrolleri geçti. Clippy genel projede stil ve kod düzeni uyarıları veriyor.
- Geçici bir projede 40 belgenin 100.000 paragrafı kullanıldı. 50 Türkçe, 50 İngilizce, 50 hata kodu, 50 sürüm sorusunda beklenen 200 satır ilk sırada açıldı. İlk 10 isabet oranı ve nDCG@10 bu üretilmiş veri için 1,00. Cevapsız 40 sorguda sonuç gelmedi. Aynı kalıplarla üretilmiş veri genel arama başarısını ölçmek için yeterli değildir. Model cevabı veya güven tahmini ölçülmedi.
- [Rust kurulum kılavuzu](https://doc.rust-lang.org/book/ch01-01-installation.html) ayrı izinle alındı ve yenilendi. Aynı kopya, içerik özeti ve 77. satırdaki alıntı doğrulandı. Bu bölümü okuyarak hazırlanan 12 soru için ilk 10 sonuçta hedef alıntı 9 sorudan 11 soruya yükseldi. Kalan soru “how to get dependencies in advance” idi. Sözlük aynı örneklere bakılarak genişletildi. Bu kontrol bağımsız değerlendirme sayılmaz.
- [Bellek ve gecikme raporu](STUDIO_RESOURCES_TR.md) iki derlemeyi aynı veriyle karşılaştırıyor. strace ile izlenen yerel senaryoda yalnız 127.0.0.1 görüldü. Özel belge gövdelerini ve arama geçmişini uzak modele gönderme yolu eklenmedi.
- Yalnızca Linux x86-64 için geliştirme paketi üretildi. macOS, Windows, donanımsal yalıtım, önceki beş yürütücü testi, dış sağlayıcılar ve kapsamlı uçtan uca kabul açık kalıyor. Görev kanıtı yedeği, kişisel arşivin taşınabilir yedeğini içermez.

## Yerel anlam araması · Linux geliştirme paketi

- MF-12 kapsamında [iki modelle denenen anlam araması](STUDIO_SEMANTIC_TR.md) eklenmiştir. Arşiv, seçili belgeler için yerel vektör ve sözcük sonuçlarını birleştirir. Her sorguda kullanıcı onayı gerekir. Varsayılan arama model başlatmaz.
- Qwen3 Embedding ve BGE-M3 ile iki farklı grupta 48 cevaplı, 16 cevapsız soru denendi. Qwen3'te 47, BGE-M3'te 48 hedef satır ilk 10 sonuçtan tekrar açıldı. Cevapsız sorgularda Qwen3 bir ilgisiz sonuç verdi. Bunlar küçük, elle etiketlenmiş karşı dil örnekleridir. 100.000 parçada anlamsal yük testi, bağımsız kalite değerlendirmesi ve kaynaklı cevap üretimi açık.
- İzinle alınan Rust kurulum belgesinde ilk 10 içinde doğru alıntı, sözcük aramasında 11/12 ve her iki modelin karma aramasında 12/12 bulundu. Önceki sürümün kaçırdığı bağımlılık sorusu iki modelde de 98. satırdan ikinci sırada açıldı. Deneme tek sayfaya özgüdür.
- CLI test paketinde 198 test geçti ve 42 test varsayılan olarak atlandı. Çalışma kopyası için ayrıca 11 test geçti. Ortak 10 testi iki kez saymıyoruz. Biçim ve tüm hedefler için derleme kontrolü başarılı. Genel projede Clippy uyarıları sürüyor.
- Model sunucusunun yanlış kimlik, farklı özellikler, geçersiz kullanım sayacı, farklı boyut, boş vektör, yeniden sıralanmış sonuç, yönlendirme veya sabit girdide farklı vektör döndürmesi ayrı denetlendi. İzin geri çekme, arşivi kapatma ve belge silinmesi sonrasında yeni grup gönderimi engellendi. Mevcut beş yalıtım testinin önkoşulları ve diğer platformlar açık kalıyor.

## Yerel modele alıntı sorma ve bellek kullanımı · Linux x86-64

- K10 için [alıntıya soru sorma ve düşük bellekli model komutu](STUDIO_LOCAL_TR.md) eklendi. Tamamen yeni bir profil ve ağ ad alanında yalnız geri döngü arabirimi açıldı. Üçüncü satırdaki Türkçe yanıt API, CLI ve Chromium ile aynı konumdan doğrulandı. Model hesabı ve dış mesajlaşma kullanılmadı. Sunucunun çevrimdışı bayrağı tek başına ağ yalıtımı sağlayamaz.
- Kaynak, sürüm, alıntı ve model adı eşleşmeden metin aktarılmaz. Tek seferlik izin ilk ağ çağrısından önce tüketilir. Eşzamanlı tekrar, yetki iptali, sunucu yönlendirmesi, yanlış model, eksik token bilgisi ve belge silme sınandı. Kullanım izni ve model seçiminden bağımsız arama varsayılan olarak korunur.
- 18 Türkçe soru içinde 12 cevaplı örnekten 10 tanesinde beklenen ifade gösterildi. Renk ve klavye kısayolu sorularında yanıt seçilemedi. Altı cevapsız örnekte sonuç boş kaldı. İlk geliştirme denemesinde, farklı bir soruya karşılık model ilgisiz ama kaynakta geçen bir satır da döndürdü. Metnin kaynakla aynı olması, anlamca doğru bir yanıtı garanti etmez.
- Türkçe aramada “Ürün” sorgusu “Ürünler” ile başlayan satırı kaçırmıştı. Aynı soru değiştirilmeden yeniden çalıştırıldı. Yaygın isimlerde tekil ve çoğul eşleşme ile doğru satır konumu korunuyor. Tam eşleşme daha yüksek puan alır. Sayı ve noktalama içeren kodlar bu genişletmeye katılmaz. Bu kurallar Türkçenin tüm eklerini çözmez.
- Grafik arayüzdeki sunucu ayarları kullanıcıya başlatma komutunu verir. Sunucu ayrı terminalden kullanıcı tarafından çalıştırılır. Formun doldurulması sağlayıcıyı kendiliğinden etkinleştirmez. 320, 390 ve 540 piksel genişlikte sağlayıcı alanları birbirinden ayrı satırlarda denetlendi. Masaüstü uygulaması kurulum testi Linux ile sınırlıdır.
- 202 CLI testi geçti, 42 test varsayılan olarak atlandı. Çalışma kopyası grubunda Chromium dahil 11 test geçti. Bunların 10'u CLI testlerinde de var. Önceki beş yalıtım testi için gereken kaynak denetimleri ve imajlar hâlâ doğrulanamadı. macOS ve Windows kurulumu, geniş karşılaştırma seti, donanım yalıtımı ve imzalı dağıtım açık.
- [Kaynak ölçümleri](STUDIO_RESOURCES_TR.md) farklı bağlam kapasitelerini, uyku ve uyanma maliyetini, servis ve tarayıcı kullanımını ayrı gösterir. Uzun süreli gerçek kullanıcı performansı, ilk denemede başarı oranı ve kabul edilen görev başına token ile maliyet hedefleri ayrı doğrulanmalıdır.
