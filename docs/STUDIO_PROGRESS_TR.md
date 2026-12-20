# Melissa Studio uygulama ve doğrulama kaydı

**Durum** · Linux x86-64 için kişisel deneme sürümü. 11 aşamalı hedef açık. Bu dalda #29 ve #28 birleştirildi. GitHub ana dalı, yayımlanmış demo ve kullanıcıların gerçek cihazları değiştirilmedi. [Yerel deneme kılavuzu](CLI_DESKTOP_TR.md) ile bir deneme klasöründe başlanabilir.

## 11 aşamanın durumu

| Aşama | Doğrulanan bölüm | Kalan kabul koşulu |
| --- | --- | --- |
| 1. Ortak çekirdek | Ayrı derlemeler, iki PR'ın birleşimi, aynı depodaki CLI ve GUI görevi, kapsam ve tekrar onay kontrolleri | Üç işletim sisteminde onay, iptal, uygulama ve geri alma eşdeğerliği |
| 2. Yerel Studio | Koyu arayüz, proje, sohbet, ayarlar, model çifti, kaynak satırları, görev paneli ve olay kayıtları. Ekranlar gömülü yerel hizmete bağlı | Çevrimdışı gerçek modelle düzeltme, yalıtılmış test, ikinci uygulama onayı, terminal ve geri alma yolculuğu. macOS ve Windows kurulumu |
| 3. Kişisel ajanlar | Depoda ajan profilleri, görev bütçesi, proje belleği ve devir mekanizmaları var | Ajan oluşturma ve kaldırma, yaşam süresi, cihazda zamanlama, proje ve ekip hafızasının ayrılması |
| 4. Model ve Fusion | Normal kullanım seçilen modele bağlı. Farklı uygulayıcı açık onay gerektiriyor. Kaydedilen çift yeniden açılabiliyor | Yerel model ve gerçek sağlayıcılarla görev ölçümü, onaylı iki rolü birlikte önerme, Unix sistem anahtar kasaları |
| 5. Arama | Çevrimdışı kod ve metin araması, Türkçe harfler, dosya adı, sembol ve sürüm araması, kaynağa bağlı satır ve eski kayıt denetimi | İzinli web arşivi, ayrı ağ izniyle yenileme, anlamsal arama, 240 soru ve 100.000 parça üzerinde ölçüm |
| 6. Performans | Beş türde 12 sabit görev ve bağımsız olumlu ve olumsuz kontroller hazır | Aynı koşullarda model çalıştırmaları ve kabul başına hız, kalite, token ve maliyet raporu |
| 7. Yalıtım | Mevcut dosya, kapsam ve depo kontrolleri sınandı. Docker ve Compose sürüm komutları çalıştı | İlk yazmadan önce ayrı kopya, proje değişikliklerini ayrı onayla ana kopyaya aktarma, kaynak sınırları ve temizleme. Linux KVM ve Firecracker, Apple Virtualization ve Windows sanallaştırma testleri |
| 8. Ekip ve kanallar | Bu sürümde hizmet yalnız yerel adrese bağlı | Ekip odaları, telefon, WhatsApp ve gruplar, SMS, iMessage, Telegram ve Discord için resmi hesap, bölge, teslim ve iptal kontrolleri |
| 9. Kişisel cihaz ağı | Tek makinede tekrar teslim ve yeniden başlatma sınandı | Eşleme, erişim iptali, çevrimdışı devir ve iki cihaz arasında tek sonuç |
| 10. Ek araçlar | Depoda araç sözleşmeleri ve eklenti kayıtları var | Alternatif çözüm karşılaştırması, yerel ses, izinli pencere ve tarayıcı, medya, mini uygulamalar, imzalı paketler ve isteğe bağlı mağaza |
| 11. Sürüm | Linux deneme paketi, otomatik Chromium kontrolleri, 20 sunucu yeniden başlatmasıyla 1.000 yerel işlem | Uzun süreli yük, cihaz ve kanal kesintileri, 720 iç deneme, üç sistemde temiz kurulum, yedekleme, güncelleme ve geri dönüş, imzalı beta ve kararlı sürüm |

**Bir sonraki teslim** · Bir deneme projesinin görünür dosyalarından ayrı bir çalışma kopyası oluşturmak. Kaynak sürümünü, planı ve onaylanan yolları kaydetmek. Değişikliği bu kopyada sınamak. Ana projede araya giren düzenlemeyi koruyup yalnız ikinci kullanıcı onayıyla uygun farkı uygulamak. İptal, başarısız kontrol ve geri alma çakışmalarını aynı akışta sınamak.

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
- **K03, K05 ve K11** · Yeniden açılan inceleme aynı görevi kullandı. Yanlış görev, değişen kapsam, değişen kaynak ve eski konuşma korumaları ayrı testlerde geçti. İkinci onayla ana projeye uygulama akışı açık.
- **K04 ve K08** · Mevcut çekirdekte hata, kaynak sürümü ve seçili değişiklikleri geri alma kontrolleri var. Arayüz sonuç belirsizse başarı göstermiyor. Kullanıcının son düzenlemesini koruyan tam masaüstü akışı açık.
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

- Bu ortamda KVM aygıtı ve sabitlenmiş SDK imajları yoktu. Docker istemcisi ve Compose kontrolü bir sanal makine testi sayılmaz.
- Mac, Mac mini, Windows ve telefon üzerinde kurulum yapılmadı. Tarayıcıda 390 ve 1440 piksel genişlikte çalıştırılan testler cihaz uyumluluğunu tek başına doğrulamaz.
- Birleşim dalı yereldir. İmzalı kurucu veya çevrimiçi yayın oluşturulmadı. Eski tarayıcı demosu yerel makineye erişmez.
