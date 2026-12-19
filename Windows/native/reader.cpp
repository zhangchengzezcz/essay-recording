#define NOMINMAX
#include <windows.h>

#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Data.Pdf.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Ocr.h>
#include <winrt/Windows.Storage.Streams.h>

#include <vector>
#include <string>
#include <algorithm>

using namespace winrt;
using namespace Windows::Storage::Streams;
using namespace Windows::Graphics::Imaging;
using namespace Windows::Data::Pdf;
using namespace Windows::Media::Ocr;

namespace {
struct Reader {
  const uint8_t* bytes;
  size_t size;
  bool pdf;

  uint32_t index=0, total=1, width=0, height=0;
  std::vector<uint8_t> pixels;


  std::wstring render(bool recognize) {
    init_apartment(apartment_type::multi_threaded);
    struct Apartment { ~Apartment() { uninit_apartment(); } } apartment;
    InMemoryRandomAccessStream stream;
    DataWriter writer(stream);
    writer.WriteBytes(array_view<const uint8_t>(bytes,bytes+size));
    writer.StoreAsync().get();
    writer.DetachStream();
    stream.Seek(0);
    InMemoryRandomAccessStream pageStream;
    if (pdf) {
      auto document=PdfDocument::LoadFromStreamAsync(stream).get();
      total=document.PageCount();
      auto page=document.GetPage(index);
      auto s=page.Size();
      if (s.Width<=0 || s.Height<=0) throw hresult_invalid_argument();
      PdfPageRenderOptions options;
      float scale=std::min(1800.f/s.Width,2400.f/s.Height);
      options.DestinationWidth(std::max(1u,static_cast<uint32_t>(s.Width*scale)));
      options.DestinationHeight(std::max(1u,static_cast<uint32_t>(s.Height*scale)));
      page.RenderToStreamAsync(pageStream,options).get();
      pageStream.Seek(0);
    }
    auto decoder=BitmapDecoder::CreateAsync(pdf?pageStream:stream).get();
    if (uint64_t(decoder.PixelWidth())*decoder.PixelHeight()>40000000) throw hresult_invalid_argument();
    auto bitmap=decoder.GetSoftwareBitmapAsync(BitmapPixelFormat::Bgra8,BitmapAlphaMode::Premultiplied).get();
    if (recognize) {
      auto engine=OcrEngine::TryCreateFromUserProfileLanguages();
      if (!engine) throw hresult_not_implemented();
      return engine.RecognizeAsync(bitmap).get().Text().c_str();
    }
    auto data=decoder.GetPixelDataAsync(BitmapPixelFormat::Bgra8,BitmapAlphaMode::Premultiplied,
        BitmapTransform(),ExifOrientationMode::IgnoreExifOrientation,ColorManagementMode::DoNotColorManage).get().DetachPixelData();
    pixels.assign(data.begin(),data.end());
    width=bitmap.PixelWidth();height=bitmap.PixelHeight();
    return L"";
  }
};


// Media decoding only. Rust owns the window, page controls, notes and lifetime of the copy.
}
extern "C" bool decode_document(const uint8_t* bytes, size_t size, bool pdf, uint32_t page,
                                bool ocr, void* context,
                                void (*receive)(void*, const uint8_t*, uint32_t, uint32_t,
                                                uint32_t, const char*)) noexcept {
  try {
    if (!size || !page || !receive) return false;
    Reader reader{bytes, size, pdf};
    reader.index = page - 1;
    auto text = winrt::to_string(reader.render(ocr));
    receive(context, reader.pixels.data(), reader.width, reader.height, reader.total, text.c_str());
    return true;
  } catch (...) {
    return false;
  }
}
