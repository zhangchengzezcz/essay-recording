#define NOMINMAX
#include <windows.h>
#include "theme.h"
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Data.Pdf.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Ocr.h>
#include <winrt/Windows.Storage.Streams.h>
#include <future>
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
  int mode; // 0 research, 1 read only, 2 report
  uint32_t index=0, total=1, width=0, height=0;
  std::vector<uint8_t> pixels;
  std::wstring note;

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

INT_PTR CALLBACK reader_proc(HWND dialog,UINT message,WPARAM w,LPARAM l) {
  if(auto paint=essay_dialog_theme(dialog,message,w,l))return paint;
  auto* r=reinterpret_cast<Reader*>(GetWindowLongPtrW(dialog,DWLP_USER));
  if (message==WM_INITDIALOG) {
    r=reinterpret_cast<Reader*>(l);
    SetWindowLongPtrW(dialog,DWLP_USER,l);
    if(r->mode!=0){
      for(int id:{504,505,506})ShowWindow(GetDlgItem(dialog,id),SW_HIDE);
      if(r->mode==2)SetDlgItemTextW(dialog,IDOK,L"另存为 PDF…");
      else ShowWindow(GetDlgItem(dialog,IDOK),SW_HIDE);
      RECT area{8,8,497,320};MapDialogRect(dialog,&area);
      MoveWindow(GetDlgItem(dialog,501),area.left,area.top,area.right-area.left,area.bottom-area.top,TRUE);
      for(int id:{502,503}){
        RECT b{};GetWindowRect(GetDlgItem(dialog,id),&b);
        MapWindowPoints(nullptr,dialog,(POINT*)&b,2);
        SetWindowPos(GetDlgItem(dialog,id),nullptr,b.left,area.bottom+8,0,0,SWP_NOSIZE|SWP_NOZORDER);
      }
    }
    SendDlgItemMessageW(dialog,505,EM_SETLIMITTEXT,30000,0);
  } else if (!r) return FALSE;
  else if (message==WM_DRAWITEM && w==501) {
    auto item=reinterpret_cast<DRAWITEMSTRUCT*>(l);
    RECT area=item->rcItem;
    SetDCBrushColor(item->hDC,essay_native_colors().group);
    FillRect(item->hDC,&area,static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    if(r->pixels.empty())return TRUE;
    BITMAPINFO info{};
    info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth=r->width;info.bmiHeader.biHeight=-LONG(r->height);
    info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;
    double scale=std::min(double(area.right)/r->width,double(area.bottom)/r->height);
    int width=int(r->width*scale),height=int(r->height*scale);
    SetStretchBltMode(item->hDC,HALFTONE);
    StretchDIBits(item->hDC,(area.right-width)/2,(area.bottom-height)/2,width,height,0,0,r->width,r->height,
      r->pixels.data(),&info,DIB_RGB_COLORS,SRCCOPY);
    return TRUE;
  } else if (message==WM_CLOSE){EndDialog(dialog,0);return TRUE;
  } else if (message==WM_COMMAND) {
    switch(LOWORD(w)){
      case IDCANCEL:EndDialog(dialog,0);return TRUE;
      case 506:case IDOK:{
        if(r->mode==2){r->note=L"save";EndDialog(dialog,1);return TRUE;}
        if(r->mode!=0)return TRUE;
        std::vector<wchar_t> buffer(32768);
        if(GetDlgItemTextW(dialog,505,buffer.data(),static_cast<int>(buffer.size()))==0){
          MessageBoxW(dialog,L"请填写内容或先识别文字。",L"资料",MB_OK);return TRUE;
        }
        r->note=(LOWORD(w)==506?L"ocr":L"note")+std::wstring(L"\n")+std::to_wstring(r->index+1)+L"\n"+buffer.data();
        EndDialog(dialog,1);return TRUE;
      }
      case 502:case 503:case 504:{
        if(GetWindowTextLengthW(GetDlgItem(dialog,505))>0 &&
          MessageBoxW(dialog,L"放弃当前尚未保存的内容？",L"资料",MB_YESNO|MB_DEFBUTTON2)!=IDYES)return TRUE;
        if(LOWORD(w)==502&&r->index>0)--r->index;
        if(LOWORD(w)==503&&r->index+1<r->total)++r->index;
        if(LOWORD(w)!=504)SetDlgItemTextW(dialog,505,L"");
        break;
      }
      default:return FALSE;
    }
  } else return FALSE;
  bool recognize=message==WM_COMMAND && LOWORD(w)==504;
  try {
    auto result=std::async(std::launch::async,[&]{return r->render(recognize);}).get();
    if(recognize){
      HWND edit=GetDlgItem(dialog,505);
      if(result.empty())MessageBoxW(dialog,L"当前页面没有识别到文字。",L"资料",MB_OK);
      else SetWindowTextW(edit,result.c_str());
    }
    InvalidateRect(GetDlgItem(dialog,501),nullptr,TRUE);
    EnableWindow(GetDlgItem(dialog,502),r->index>0);
    EnableWindow(GetDlgItem(dialog,503),r->index+1<r->total);
    auto title=std::wstring(r->mode==2?L"过程报告预览 · ":r->mode==1?L"预览 · ":L"资料 · ")+std::to_wstring(r->index+1)+L" / "+std::to_wstring(r->total);
    SetWindowTextW(dialog,title.c_str());
  }catch(...){
    MessageBoxW(dialog,recognize?L"无法识别，请检查系统 OCR 语言包。":L"无法预览该文件。",L"essay recording",MB_OK);
    if(!recognize)EndDialog(dialog,0);
  }
  return TRUE;
}
}

extern "C" const char* read_document(HWND owner,const uint8_t* data,size_t size,bool pdf,int mode,uint32_t page) {
  static thread_local std::string output;
  Reader reader{data,size,pdf,mode};
  reader.index=page>0?page-1:0;
  DialogBoxParamW(GetModuleHandleW(nullptr),MAKEINTRESOURCEW(500),owner,reader_proc,reinterpret_cast<LPARAM>(&reader));
  output=winrt::to_string(reader.note);
  return output.c_str();
}
