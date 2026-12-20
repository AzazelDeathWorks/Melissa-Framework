# Melissa Studio kişisel ajanları

**Kapsam** · Yerel geliştirme sürümü. Bir ajan bir projede belirli sayıda iş yapar. İzinler ayrı ayrı seçilir. Ajanlar için arka planda ayrı birer model, işlem ya da sanal makine başlatılmaz.

## İlk ajanı çalıştırma

1. [Deneme projesini açın](CLI_DESKTOP_TR.md). Sol panelde **Kişisel ajanlar** düğmesini seçin.
2. **Yeni ajan** ile bir ad, kalıcı veya süreli kullanım ve toplam iş hakkı belirleyin. **Projede salt okunur arama** seçili kalsın. Model seçmeden **Ajan oluştur** düğmesine basın.
3. Arama terimlerine `Aralık` yazın ve **Ara** düğmesine basın. Eşleşen dosya adını seçerek numaralı satırları inceleyin. Dosyanın içeriği değişmişse yeniden arayın.
4. İkinci bir ajan oluşturun. Birinci ajanda bir aramayı bir dakika sonrasına planlayın. İş başlamadan önce hedefi seçip **Devret** düğmesine basabilirsiniz. Hedef ajanda iş sırasını ve ayrılan hakkı kontrol edin. **İptal et** yalnız sıradaki işlerde görünür.
5. Aynı veri dizini ve projeyle tekrar açın. İş geçmişi ve kalan haklar korunur. **Kaydı sil** tek sonucu temizler. **Ajanı sil** o ajanın notunu, sahip olduğu işleri ve sonuçları kaldırır.

Bir projede en fazla 24 ajan, toplam 48 iş ve 2 MiB şifrelenmemiş kayıt içeriği desteklenir. Kayıtlar diske şifreli yazılır. Eski sonuçları silerek yeni işlere yer açın. Kısa ömürlü ajanların saklama süresi 1–1440 dakika, ajanın toplam iş hakkı 1–1000 aralığındadır. Uygulama kapalıyken süresi biten bir ajan, proje tekrar açıldığında veya sonraki erişimde temizlenir. Kimlik, kapanış zamanı ve durum gibi asgari işlem bilgileri kalır. Bu işlem işletim sistemi yedeklerini, eski disk bloklarını veya kullanıcının ayrıca kaydettiği kopyaları silemez.

## Yerel modele soru sorma

Yerel arama model kullanmaz. Model özelliği için kullanıcı kendi bilgisayarındaki güvendiği sunucuyu seçer. Kurulum modeli indirmez. Yalnız cihaz içindeki bir modele bağlandığını ve başka bir sisteme veri göndermediğini ayrıca doğrulayın. Programın yerel bağlantı kısıtı, ayrı çalışan sağlayıcının ağ erişimini yönetmez.

- **Ayarlar** içinde anahtarsız bir Chat Completions sağlayıcısı seçin. Sayısal bir yerel HTTP adresi kullanın. Örneğin sunucu 11434 portunda dinliyorsa temel adres `http://127.0.0.1:11434/v1` olabilir. Modelin döndürdüğü gerçek model kimliğini ve desteklediği sınırları girin.
- Yerel sunucunun gerçekten ücretsiz olması durumunda giriş ve çıkış fiyatını açıkça 0 olarak kaydedin. Fiyat bilinmiyorsa veya bir ücret varsa bu ajan çağrısı kapalı kalır. API kullanımına izin verin. Bu izin diğer sohbetler için de geçerlidir. Uzak bir sağlayıcıyla sohbet etmeden önce ayarlarınızı kontrol edin. Fusion kapalı olmalıdır.
- Yeni ajanda model iznini açın, yanıt başına en çok 2048 token ve model sınırı içinde bir değer seçin. Dosya erişimi istemiyorsanız arama iznini kaldırın. Var olan bir ajana kendiliğinden yeni izin verilmez.
- **Özel not** yalnız o ajanın sorularına eklenir. Hassas bilgi yazmayın. **Yerel modele sor** seçiliyken soru, varsa kaydedilmiş not ve açıkça yazdığınız kaynak aramasının en fazla beş eşleşmesi modele iletilir. Dosya yolu ve satır özeti de bu içeriğin parçasıdır. Geçmiş konuşmalar, başka ajan notları ve ekip bilgileri eklenmez. API anahtarı iletilmez.
- Model kimliği, bağlantı, yanıt sınırı, kullanım izni ve fiyat yeniden denetlenir. Model veya bağlantı değişirse çağrı bekler. Kullanıcı eski ayarları geri yükleyebilir veya yeni bir ajan oluşturabilir. Sunucu yanıtında aynı kimlik, token sayıları ve tek metin yanıtı gerekir. Yanıtlar eylem izni vermez. Sunucu tarafında 60 saniyeyi geçebilecek işler bu kısa çağrı için uygun olmayabilir.

Bir soru için en çok bir model çağrısı denenir. İstek yönlendirmesi ve otomatik yeniden deneme kapalıdır. Anahtar, uzak model, dosya yazma, terminal, eklenti, mesaj gönderme ve ekip erişimi bu kişisel ajan izinlerine dahil değildir. Kod düzenlemeleri için Studio'nun ayrı onaylı sohbet akışını kullanın.

## Zamanlama, bütçe ve kesinti

- Geleceğe yalnız tek seferlik yerel arama konabilir. En fazla yedi gün erteleyin. Süreli ajanın sona ermesinden önce çalışabilecek bir zaman seçin.
- Bir bekleyen iş bir hakkı ayırır. Çalışma başlarken bir hak tüketilir. Başarısız ve kesilmiş işlemler de hak tüketir. Başlamamış arama iptalinde hak serbest kalır. İş başladıktan sonra bu panelde durdurma desteği yoktur.
- Bekleyen bir arama en fazla bir kez, aynı projedeki geçerli arama iznine ve hakkına sahip başka bir ajana devredilir. Özel notlar, önceki yanıtlar ve model izinleri devredilmez. Devredilen iş artık alıcıya aittir. Gönderenin rastgele kimliği devir denetimi için işin kaydında kalır.
- Zamanlayıcı Studio açıkken seçili projeyi izler. Kapalıyken veya farklı bir proje açıkken bekleyen işler proje tekrar açıldığında ele alınır. Başka bir terminaldeki değişikliklerin fark edilmesi bir dakika sürebilir. Projede tek ajan işi yürütülür.
- Her değişiklik proje kimliği ve güncel revizyona bağlıdır. Bir iş başlatılmadan önce kaydı kalıcılaştırılır. Başka bir süreçte yürütücü kilidi hâlâ tutuluyorsa ikinci deneme reddedilir. Kesintiden sonra kilidi kaybolan iş **Kesildi** olarak işaretlenir. Sonucu belirsiz bir çağrı otomatik tekrarlanmaz.
- Yerel kullanıcı hesabı ve Melissa veri dizini güven sınırıdır. Unix sistemlerinde kasa anahtarı yalnız hesap sahibinin erişebildiği 0600 izinli dosyada tutulur. Sistem anahtar zinciri desteği hâlâ açık. Ajan verileri klasör yolu ve dosya sistemi kimliğine bağlanır. Klasörün değiştirilmesi eski kişisel hafızayı yeni projeye açmaz. Ekip hafızası ve cihazlar arası eşleme bu sürümde etkin değildir. Tek görev yedeği bu ayrı proje kayıtlarının yedeğini içermez.

## Terminal ve API

Önce aynı veri dizininde Studio'yu başlatın veya `melissa --home PATH init` komutunu çalıştırın.

```sh
./melissa --home "$HOME/.melissa-studio-deneme" --json agents --workspace "$HOME/Melissa-Deneme"
```

Değişiklikleri `--json agents --stdin --workspace PATH` komutuna standart girdiden JSON olarak iletin. Özel notları komut satırı argümanlarına koymayın. Yerel GUI, oturum anahtarıyla korunan `POST /api/agents` adresinde aynı sözleşmeyi kullanır. Listeleme gövdesi `{"action":"list"}` şeklindedir. Her değişiklikte son yanıttaki `project` ve `revision` değerleri kullanılmalıdır.

```json
{
  "action": "change",
  "project": "SON_YANITTAKI_PROJE_KIMLIGI",
  "revision": 0,
  "operation": {
    "kind": "create",
    "name": "Takvim",
    "lifetime_minutes": 60,
    "search": true,
    "model_id": null,
    "output_tokens": 0,
    "runs": 5
  }
}
```

| İşlem | Alanlar ve anlamları |
|---|---|
| create | Kalıcı ajan için lifetime_minutes boş bırakılır. Model izni için local_model.id ve geçerli output_tokens gerekir. |
| note | agent ve note. Boş metin notu siler. |
| run | agent, query, question ve delay_seconds. Model sorusunda süre 0 olmalıdır. Aramasız soruda query boş metindir. |
| handoff | job ve target. İki değer de kimliktir. |
| cancel, forget | job. Sırasıyla bekleyen işi iptal eder veya kapanmış kaydı siler. |
| remove | agent. Başlamış bir iş varken silme reddedilir. |
| run_due | O anda zamanı gelmiş en eski tek aramayı işler. |

## Tekrar test etme

```sh
cargo +1.98.0 test --locked -p melissa-cli --lib agents::
cargo +1.98.0 build --release --locked -p melissa-cli --bin melissa
export MELISSA_BIN="$PWD/target/release/melissa"
STUDIO_AGENT_PEAK_KIB=32768 python3 -B tools/studio-tests/agent_resources.py
```

Chromium kontrolleri için `tools/studio-tests` altındaki kilitli Playwright bağımlılığını ve tarayıcıyı kurun. `CHROMIUM` değişkenine yerel çalıştırılabilir dosyayı verin. Ardından depo kökünde `node tools/studio-tests/agents.cjs` çalıştırın.

Gerçek model deneyi Linux, Python 3.12, yerel llama-server ve GGUF modeli gerektirir. Test araçları otomatik model indirmez. `LLAMA_SERVER` ve `LOCAL_GGUF` dosya yollarını verin. `STUDIO_AGENT_BROWSER=1 python3 -B tools/studio-tests/local_model.py` yalıtılmış bir deneme profilinde önce API üzerinden sonra tarayıcıdan yerel sunucuya soru sorar. `sh tools/studio-tests/trace_local.sh` ayrıca strace gerektirir. Bu deneme tarayıcıyı başlatmadan gözlenen IP hedeflerini raporlar. Ekran görüntülerini yalnız deneme klasörüne kaydetmek için `STUDIO_SHOTS` belirleyin.

## Linux geliştirme paketini hazırlama

Depo kökünden derleme yaptıktan sonra `bash tools/studio-tests/package_linux.sh hedef-klasor` komutunu çalıştırın. `MELISSA_BIN` belirtilmediğinde `target/release/melissa` kullanılır. Araç, belge listesini ve yürütülebilir dosyayı SHA-256 ile denetler. Var olan arşivin üzerine yazmaz. Aynı girdiler, aynı sürüm kimliği ve aynı zaman bilgisi sabitlenerek paketleme tekrarlanabilir. Kaynak ZIP dosyasından çalışırken `MELISSA_SOURCE_REVISION` ve `SOURCE_DATE_EPOCH` değerlerini ayrıca belirleyebilirsiniz. Dağıtım imzası ve farklı makinelerde aynı ikili dosyayı üreten derleme ayrı kabul koşullarıdır.
