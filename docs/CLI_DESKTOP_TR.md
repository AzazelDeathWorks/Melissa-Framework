# Melissa Studio yerel deneme kılavuzu

Bu sürümde koyu arayüz, Melissa komut satırı uygulamasının içinde gelir. Kullanım için Node.js kurulumu gerekmez. Bir model veya sanal makine imajı paketle gelmez.

[Düşük bellekli yerel modeli başlatma ve alıntıya soru sorma](STUDIO_LOCAL_TR.md) kılavuzu ayrı sunucu kurulumunu ve sınırları açıklar.

## İlk deneme

Bu Linux x86-64 paketi glibc 2.39 veya daha yeni sürüm ve libgcc_s gerektirir. `getconf GNU_LIBC_VERSION` ile cihazınızdaki sürümü kontrol edin. Deneme arşivini açın. Çıkardığınız klasörde aşağıdaki komutları çalıştırın. İlk denemede boş bir klasör ve ayrı bir Melissa veri dizini kullanıyoruz. Önemli projelerde yazma yetkisi vermeden önce [durum raporunu](STUDIO_PROGRESS_TR.md) okuyun.

```sh
mkdir -p "$HOME/Melissa-Deneme"
if [ ! -e "$HOME/Melissa-Deneme/tarih-ornek.txt" ]; then
  printf 'Türkçe tarih filtresi\nAralık örneği\n' > "$HOME/Melissa-Deneme/tarih-ornek.txt"
fi
./melissa --home "$HOME/.melissa-studio-deneme" gui --workspace "$HOME/Melissa-Deneme"
```

Tarayıcının otomatik açılmasını istemiyorsanız `gui` sonrasına `--no-open` ekleyin. Terminalin gösterdiği oturum adresini aynı cihazda açın. Bu adres erişim bilgisi içerir. Adresi paylaşmayın veya bir dış ağa yönlendirmeyin. Çıkış düğmesi veya terminalde Ctrl+C sunucuyu durdurur.

1. **Proje dosyaları** bölümünü açın. “ARALIK” yazıp Ara düğmesine basın. Dosya adını seçin. İkinci satır vurgulanır. Bu işlem için API anahtarı ve model gerekmez.
2. **Görevler** bölümünden terminalde oluşturduğunuz kayıtları inceleyin. Etkin çalışma klasörüyle görev klasörünü karşılaştırın. Aynı veri dizinindeki diğer projelerin görevleri de listelenebilir.
3. **Ayarlar** içinden kendi yerel sunucunuzu veya sağlayıcınızı seçin. Yerel kullanımda yalnız cihazınıza bağlı adresi, sunucunun desteklediği protokolü, model adını ve gerçek sınırları girin. Model çağrısına ayrıca izin verin. Seçtiğiniz uzak sağlayıcı, sohbet ve izinli bağlamı alabilir.
4. **Plan** kipinde inceleme başlatın. Uygulama öncesinde proje yolunu, dosyaları, komutları ve görev kimliğini inceleyin. Bilinmeyen fiyat, eksik ortam veya güncelliğini yitirmiş kaynak işlemi durdurabilir. Plan kipinde yazma kapalıdır. İzin verdiğiniz dosyaları ve kontrolleri uygulamak için normal sohbete dönün. Geliştirme sürümünü önce atılabilir bir projede deneyin.
5. **Kişisel ajanlar** bölümünden kalıcı veya süreli bir ajan oluşturun. Arama, soru, özel not, iş bütçesi ve zamanlayıcı için [ajan kılavuzuna](STUDIO_AGENTS_TR.md) bakın.
6. **Kaynak arşivi** içinden Kaynak ekle seçeneğine tıklayın. “Aralık ayında yedekleme başlar.” metnini “Takvim” adıyla kaydedin. `backup` aramasıyla Türkçe alıntıyı açın. [Belge güncelleme ve ağ izinleri](STUDIO_LIBRARY_TR.md) ayrı açıklanır. Model ile iki dil arasında arama için [anlam araması kılavuzunu](STUDIO_SEMANTIC_TR.md) inceleyin.

Aynı deneme alanına ikinci bir terminalden bir görev ekleyebilirsiniz. Görevler panelinde Yenile düğmesini kullanın.

```sh
./melissa --home "$HOME/.melissa-studio-deneme" --json task new \
  --workspace "$HOME/Melissa-Deneme" --goal "Tarih filtresini incele" \
  --profile melissa.code.implementer
```

## Değişiklikleri uygulama ve geri alma

1. Studio veya etkileşimli terminal sohbetinde öneriyi açın. İlk onay, modelin ve gösterilen kontrollerin ayrı kopyada çalışmasına izin verir. Ücretli bir sağlayıcı seçiliyse onaylanan bütçe geçerlidir. Yalnız kaynak politikasının izin verdiği dosyalar kopyalanır. Kopya veri dizininin yanında rastgele isimli bir klasörde tutulur.
2. Görev tamamlanıp proje kontrolleri geçince **Değişiklik** sekmesinde **Aktarımı incele** düğmesine basın. Her dosyanın önceki ve yeni metnini, ana proje yolunu ve silinecek dosyaları kontrol edin. **Onayla ve projeye aktar** düğmesi özgün proje dosyalarını günceller. Vazgeçmek yalnızca incelemeyi kapatır.
3. Aynı sekmeden **Geri almayı incele** ile ters değişikliği kontrol edin ve gerekirse onaylayın. Uygulama ve geri alma için ayrı onaylar gerekir. Ana projeye sonradan yaptığınız düzenleme görünür dosyalardan herhangi birini değiştirirse eski işlem durur.
4. **Kopyayı temizle** ile çalışma klasörünü, dosya sayısını ve boyutunu kontrol edin. Aktarılmamış işler kaybolabilir. Onaydan sonra yalnız kayıtla eşleşen kopya kaldırılır. Başlangıç dosyaları ve işlem kanıtları şifreli görev geçmişinde kaldığı için başarılı aktarım sonrasında geri alma kullanılabilir. Kullanıcı tarafından eklenmiş dosya, gizli dosya veya bağlantı varsa klasörü elle inceleyin.
5. Çok dosyalı işlemler kısmen tamamlanabilir. Durum `reconcile` ise değişiklikleri ve işlem kayıtlarını inceleyin. Otomatik tekrar kapalıdır. Onaylı aynı isteğin yeniden gönderilmesi ikinci kez yazma yapmaz.

Etkileşimli terminalde `/apply` çalışma önerisini açar. `/publish` ana projeye yerel aktarımı, `/undo` bu aktarımı geri almayı sağlar. Uzak depoya gönderim yapılmaz. Daha eski bir görev için aşağıdaki komutlarda `TASK` yerine görev kimliğini, `DIGEST` yerine ilgili önizlemenin `review_digest` alanını yazın. Aynı `--home` değerini kullanın.

```sh
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-status TASK
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-preview TASK
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-apply TASK --digest DIGEST
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-undo-preview TASK
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-undo TASK --digest DIGEST
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-cleanup-preview TASK
./melissa --home "$HOME/.melissa-studio-deneme" --json task stage-cleanup TASK --digest DIGEST
```

**Sınırlar** · Bu sürümde en fazla 128 UTF-8 metin dosyası ve toplam 1 MiB önceki ve yeni içerik incelenebilir. Yeni dosyanın üst klasörü ana projede mevcut olmalıdır. İzin değişiklikleri, boş dizinler ve ikili dosyalar aktarılmaz. Ayrı kopya bir dosya sınırı sağlar. Sanal makine güvenliği ayrıca sınanmalıdır. Gelişmiş `task new --recipe` ve doğrudan proje yürütme komutları kendi çalışma klasörlerini kullanmayı sürdürür. Onlarda atılabilir bir kopya seçin.

## Model seçimi ve kayıtlar

- Normal kullanım seçtiğiniz modele bağlı kalır. Başka sağlayıcı kaydetmek sessiz geçiş için izin vermez. Hata veya kota sorunu olduğunda ayarları siz değiştirirsiniz.
- Fusion için etkin model sohbet ve planlama rolündedir. Farklı bir uygulayıcı seçip onaylayın. Çift, yeni görevler için geçerlidir. Otomatik öneri, yalnız açıkça işaretlenen ve kayıtlı anahtarı olan HTTPS sağlayıcıları arasından bir uygulayıcı önerir. Sıralama eşit miktarda girdi ve çıktı için kayıtlı ücretleri kullanır. Kalite sıralaması yapılmaz.
- Windows'ta depo anahtarı kullanıcı DPAPI korumasından yararlanır. Unix sistemlerinde anahtar yalnız sahibinin erişebildiği bir dosyada tutulur. macOS Keychain ve Linux Secret Service desteği bu sürümde tamamlanmadı. Deneme dizininizi, oturum bilgilerinizi ve anahtarlarınızı paylaşmayın.
- Proje araması yalnızca görünür UTF-8 dosyalarını kullanır. Tek sorgu 1–8 terim ve en fazla 256 bayttır. Dizin 20.000 dosya, dosya başına 8 MiB ve toplamda 32 MiB ile sınırlıdır. İlk 40 sonuç gösterilir. Arama sonucu eskiyse yeniden arayın. Açılan satır görünümü uzun satırları 1.024 karakterde keser.
- Sunucudan bağlantı kesilirse son bilinen veriler gösterilir. Yeniden bağlanınca görev kayıtları tekrar okunur. Bir işlemin durduğunu Görevler panelinden doğrulayın.

## Kaynaktan derleme

Depo kökünde Rust 1.98.0 ile çalıştırın.

```sh
cargo +1.98.0 build --locked -p melissa-cli --bin melissa
./target/debug/melissa --version
```

Terminal komutları [CLI rehberinde](CLI_TR.md), proje yürütme koşulları [ortam rehberinde](PROJECT_RUNTIME_TR.md) açıklanır.
