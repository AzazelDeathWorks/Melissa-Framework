# Melissa Studio · İsteğe bağlı anlam araması

**Kullanım** · Çeviri veya farklı kelimelerle aynı konuyu bulmak için arşivdeki metinleri yerel gömme modeliyle karşılaştırabilirsiniz. Standart arama model kullanmaz. Modeli kendiniz başlatır, adını ve kullanacağı belgeleri kendiniz seçersiniz. Studio model indirmez, sohbet modelinizi değiştirmez ve başka sağlayıcı denemez.

## İlk deneme

1. Aşağıdaki iki seçenekten birini kendi cihazınızda başlatın. Dış ağ kullanmayan, güvendiğiniz bir sunucu kullanın. Hazır bir model olmadan da [sözcük araması](STUDIO_LIBRARY_TR.md) kullanılabilir.
2. **Ayarlar → API Kullanım Onayı** ayarını inceleyin. Model çağrılarında gerekli olan bu genel ayar uygulamanın diğer model işlevleri için de geçerlidir. Arşiv erişimi için ek izin gerekir.
3. Bir proje açın. **Kaynak arşivi → Kaynak ekle** yoluyla yalnız deneme için bir belge kaydedin. Örneğin `Lost files can be recovered from the latest snapshot in the recovery panel.`
4. “Yanlışlıkla sildiğim belgeleri nasıl geri getirebilirim?” yazın. **Anlam araması ekle** seçeneğini işaretleyin. Biçim, sunucunun bildirdiği model adı ve bağlantı noktasını girin. Yalnız aramaya katılmasını istediğiniz belgeleri seçin.
5. Bilgileri ve metinleri göndereceğiniz yerel sunucuyu kontrol edin. İzin verdikten sonra **Seçilen belgelerde ara** düğmesine basın. İlk sorgu seçili metinlerin vektörlerini hazırlar. Sonraki sorgularda aynı seçim korunmuşsa bellekteki vektörler kullanılabilir. Her anlam araması ayrı onay gerektirir.
6. Bir sonuca tıklayın. İçerik özeti ve satır numarasıyla yerel kopyayı doğrulayın. Benzerlik sayısı modelin iki metni ne kadar yakın gördüğünü gösterir. Bilginin doğruluğunu veya cevap olasılığını ölçmez. Sistem alıntı listesi sunar. Yanıt üretmek için başka bir modele kendiliğinden geçmez.

## Yerel sunucu

Bu pakette sunucu ve model ağırlıkları yoktur. Denemelerde [llama.cpp b13526](https://github.com/ggml-org/llama.cpp/releases/tag/b13526) ve aşağıdaki GGUF sürümleri kullanıldı. Ağırlıkların SHA-256 değerlerini kaynağın yayımladığı özetlerle karşılaştırın. Yalnız kullanma izniniz olan modelleri açın.

| Model | Denenen dosya | Lisans bilgisi | Sunucu adı | Başlangıç eşiği |
| --- | --- | --- | --- | ---: |
| [Qwen3 Embedding 0.6B](https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/tree/370f27d7550e0def9b39c1f16d3fbaa13aa67728) | Qwen3-Embedding-0.6B-Q8_0.gguf | Apache-2.0 | qwen3 | 0,30 |
| [BGE-M3](https://huggingface.co/ggml-org/bge-m3-Q8_0-GGUF/tree/9eba04c5d75ba5a1595e45de734d36bef4e5cb98) | bge-m3-q8_0.gguf | MIT | bge_m3 | 0,50 |

İlk komut Qwen3 için, ikinci komut BGE-M3 içindir. Birini seçin. İkisi aynı portu kullanır. Buradaki 512 bağlamı, kısa paragraflarla yapılan kaynak denemesi içindir. Uzun paragraflarda sunucunun bağlam ve yığın boyutlarını uygun şekilde büyütün. Daha büyük boyutlar ek bellek kullanabilir.

```sh
llama-server --offline --no-ui --host 127.0.0.1 --port 8081 -m Qwen3-Embedding-0.6B-Q8_0.gguf --alias qwen3 --embedding --pooling last -np 1 -t 2 -ngl 0 -c 512 -b 512 -ub 512
```

```sh
llama-server --offline --no-ui --host 127.0.0.1 --port 8081 -m bge-m3-q8_0.gguf --alias bge_m3 --embedding --pooling cls -np 1 -t 2 -ngl 0 -c 512 -b 512 -ub 512
```

Arşivin kapatılması Studio'nun dizinini serbest bırakır. Ayrı başlattığınız model sunucusu açık kalır. Belleği geri almak için sunucunun terminalinde Ctrl+C kullanın.

## Güven sınırları

- Yalnız sayısal `127.0.0.1` adresi ve 1024–65535 arasındaki seçili port kullanılır. Model listesi ve vektör çağrılarında yönlendirme, vekil sunucu, kimlik bilgisi ve otomatik tekrar yoktur. Tek model beklenir. Model listesi, isim, boyut, yanıt sırası, vektörlerin sayısal geçerliliği ve kullanım kaydı denetlenir.
- Studio'nun normal sohbet anahtarı ve konuşma geçmişi iletilmez. Seçtiğiniz metinler, sorgu, biçime göre kısa bir arama yönergesi ve sabit bir denetim kelimesi yerel sunucuya gidebilir. Proje dosyaları ayrı sözcük taramasında kalır. Yerel sunucunun kendi günlükleri ve dış ağ davranışı Studio'nun denetimi dışındadır.
- Aynı seçimde model özellikleri değişirse veya sabit girdinin vektörü belirgin şekilde farklılaşırsa eski dizin kullanılmaz. Bu kontrol, sunucunun gerçekten hangi ağırlıkları çalıştırdığının kriptografik ispatı değildir. Yeni bir seçim yapmadan önce arşivi kapatın ve çalıştırdığınız modeli doğrulayın.
- Arama sürerken **Durdur**, pencereyi kapatma veya genel onayı geri çekme kalan işlemi durdurur. Gönderilmiş bir metin geri alınamaz. Sunucu başlamış bir hesabı tamamlayabilir. Her yeni grup öncesinde proje kimliği, katalog sürümü ve izin kontrol edilir. Bir proje değişikliği veya eski kayıt sonucunun gösterilmesi engellenir.
- En fazla 16 belge, 128 KiB metin ve 512 parça seçilebilir. İstek başına 8 parça ve 20 saniye, işlem başına 120 saniye sınırı vardır. En çok 2048 boyut desteklenir. Açık metinler sorgu boyunca topluca bellekte tutulmaz. Dizin şifrelenmiş kaynağın kimliğine bağlanır. 8 bit vektörler yalnız RAM'de kalır. İki dakikalık hareketsizlik, arşivi kapatma veya dizin değişikliği önbelleği serbest bırakır.
- SQLite FTS5 üzerinde BM25 sözcük sıralaması, iki dilli sözlük genişletmesi ve kosinüs benzerliğinden gelen sıralamalar birleştirilir. Terim isabeti ağırlığı daha yüksektir. Semboller, hata kodları ve sürüm kısıtları korunur. Seçilen eşik yalnız anlamsal adaylara uygulanır. Terim eşleşmesi ayrıca gösterilebilir.
- 100.000 parçalık sözcük deneyi ile en fazla 512 parçayı işleyen bu anlam araması farklı ölçümlerdir. Kapsamlı anlamsal dizin, yüz bin gerçek vektörle gecikme testi ve bağımsız kullanıcı değerlendirmesi henüz açık.

## Terminal

[Arşiv komutundaki](STUDIO_LIBRARY_TR.md) güncel proje ve sürüm bilgilerini kullanın. `operation` alanı aşağıdaki biçimdedir. Kimlikleri kendi listenizden doldurun. Komutun her çağrısında yeni bir süreç açılır. Arayüzde aynı oturumdaki bellek önbelleği tekrar kullanılabilir.

```json
{
  "kind": "hybrid",
  "query": "Silinen belgeleri nasıl kurtarırım?",
  "embedding": {
    "port": 8081,
    "model": "qwen3",
    "format": "qwen3",
    "sources": ["BELGE_KİMLİĞİ"],
    "allow_local": true,
    "min_similarity_milli": 300
  }
}
```

## Tekrar üretme

Linux'ta kaynak deposundan çalıştırın. `LLAMA_SERVER` ve `EMBED_GGUF` değişkenlerini kendi dosyalarınızın mutlak yollarına ayarlayın. İkinci modelde `EMBED_FORMAT=bge_m3` ve o modele ait dosyayı kullanın. Python 3.11+, Chromium, Playwright ve ağ izleme için strace gerekir.

```sh
CARGO_PROFILE_RELEASE_STRIP=symbols cargo +1.98.0 build --release --locked -p melissa-cli --bin melissa
export MELISSA_BIN="$PWD/target/release/melissa"
export EMBED_FORMAT=qwen3
python3 -B tools/studio-tests/semantic_contract.py
python3 -B tools/studio-tests/semantic_quality.py
python3 -B tools/studio-tests/semantic_followup.py
sh tools/studio-tests/trace_local.sh semantic
CHROMIUM=/usr/bin/chromium python3 -B tools/studio-tests/semantic_browser.py
```

Sunucu ile test, yeni yerel profile ve ayrı geçici projeye bağlanır. Model dosyaları kendiliğinden indirilmez. İlk test yalnız yerel protokol düzeneğini kullanır. Ayrı bir çevrimiçi kontrol için `STUDIO_FETCH_RUST_BOOK=1 python3 -B tools/studio-tests/semantic_chapter.py` komutu Rust kurulum bölümünü izinle getirir. Bu belgeye ait 12 sorguyu yerel kopyayla sınar.

## Sonuçlar · Linux x86-64

İki küçük soru grubunu elle hazırladık. Her birinde 12 Türkçe ve 12 İngilizce soru karşı dildeki 24 paragrafla eşleştirildi. Ayrıca 8 soru için arşivde cevap yoktu. İlk grup eşik seçimine yardım etti. İkinci grubun soruları bu eşikler seçildikten sonra yazıldı. Sonuçlara göre yeniden ayar yapılmadı. Testler dışarıdan bağımsız bir kalite çalışması sayılmaz.

| Model ve grup | Doğru ilk sıra | İlk 10 içinde doğrulanan satır | Cevapsız soruda boş sonuç | İlk sorgu | Sıcak p95 | Melissa tepe RSS | Model tepe RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Qwen3 · ilk | 22/24 | 23/24 | 8/8 | 3.651 ms | 359 ms | 18,5 MiB | 741,5 MiB |
| BGE-M3 · ilk | 24/24 | 24/24 | 8/8 | 2.436 ms | 144 ms | 18,1 MiB | 756,1 MiB |
| Qwen3 · ikinci | 19/24 | 24/24 | 7/8 | 3.641 ms | 336 ms | 18,5 MiB | 741,7 MiB |
| BGE-M3 · ikinci | 24/24 | 24/24 | 8/8 | 2.295 ms | 233 ms | 18,3 MiB | 756,1 MiB |

- Bu denemede BGE-M3 daha sık doğru satırı ilk sıraya koydu ve daha hızlıydı. Qwen3 yaklaşık 14–15 MiB daha az model belleği kullandı. İkinci grupta ay tutulması sorusuna ilgisiz eşleşme döndürdü. İki modelin eşikleri farklıdır. Sözlük araması, başka dilde ve farklı kelimelerle yazılan bu iki gruptaki 48 soruda hedef satırı bulamadı.
- 512 bağlamlı, iki işlemci iş parçacıklı yerel sunucu kullanıldı. İlk sorgu 24 paragrafın vektörlerini içerir. Ayrı sunucunun açılma süresi hariçtir. Her turda kalan 31 sıcak sorgu için p95 hesaplandı. Her yapılandırma bir kez ölçüldü. Yük farkları ve örneklem boyutu genelleme yapmayı sınırlar. Tarayıcı ayrı test edildi.
- İlk grupta Qwen3 1.563, BGE-M3 933 girdi tokenı bildirdi. İkinci grupta sayılar 1.540 ve 920 oldu. Her model farklı bir sözcük kodlayıcı ve sorgu biçimi kullanır. Bu sayılar yalnız gömme isteklerine aittir. Kod düzeltme maliyeti veya kabul başına tasarruf iddiası içermez.
- Her denemede 24 × 1.024 adet 8 bit sayı için 24 KiB veri saklandı. 32 bit saklandığında aynı değerler 96 KiB gerektirirdi. Boyutlar vektör verisine aittir. Üstveri, sözcük dizini, model ve süreç giderleri ayrıca gelir.
- Aynı sunucu çıktısında tam hassasiyetli kosinüs sıralamasıyla 8 bit hesabın ilk adayı 128 sorgu-model çiftinden 127'sinde aynıydı. En büyük mutlak kosinüs farkı 0,00244 oldu. Yuvarlama, yakın sonuçların sırasını değiştirebilir. Bu deneydeki iki modelin ağırlıkları Q8_0 biçimindedir. Bu karşılaştırma yalnız saklanan belge vektörlerini inceler.
